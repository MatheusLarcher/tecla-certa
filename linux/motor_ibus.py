"""Motor do IBus: deixa as teclas passarem, mostra a sugestão ao lado da palavra e troca no espaço.

Nada do que é digitado vai para arquivo ou log. Nenhuma troca acontece sem o programa confirmar que o texto antes do
cursor é o que foi digitado, e toda troca é conferida logo depois: o GTK nem sempre avisa quando o mouse muda o cursor.
A IA segue a mesma regra, e só recebe o que o programa confirmou.
"""
import ctypes
import json
import os
import sys
import time
from fnmatch import fnmatchcase
from functools import partial
from pathlib import Path

import gi

gi.require_version("IBus", "1.0")
from gi.repository import Gio, GLib, GObject, IBus  # noqa: E402

import ajustes  # noqa: E402
from ia import Ia  # noqa: E402

PARADO = 0.4  # s sem tecla para mostrar o balão de uma palavra que ainda pode crescer
CONFERE = 40  # ms entre uma olhada e outra para ver se a troca caiu no lugar
DESISTE = 3  # s sem o programa mostrar a troca: fica como está
MAIOR_FRASE = 600  # letras; muito acima disso o programa já não informa o começo
PAUSA = 600  # ms sem tecla para a IA ler a frase
PALAVRAS = 6  # ou a cada tantas palavras, para quem não faz pausa
VALIDADE = 6  # s; depois disso a resposta da IA não entra mais
SOLTOU = IBus.ModifierType.RELEASE_MASK
TECLAS = {"Ctrl": IBus.ModifierType.CONTROL_MASK, "Alt": IBus.ModifierType.MOD1_MASK,
          "Super": IBus.ModifierType.MOD4_MASK, "Shift": IBus.ModifierType.SHIFT_MASK}
ATALHOS = TECLAS["Ctrl"] | TECLAS["Alt"] | TECLAS["Super"]
CORRIGE_EM = (IBus.InputPurpose.FREE_FORM, IBus.InputPurpose.ALPHA)  # fora: senha, endereço, e-mail, número, terminal
ESCONDIDO = IBus.InputHints.HIDDEN_TEXT | IBus.InputHints.PRIVATE


class Corretor:
    """A biblioteca em Rust. Ver motor/src/c.rs."""

    def __init__(self):
        c = self.c = ctypes.CDLL(str(ajustes.AQUI / "libtecla_certa.so"))
        c.tc_abrir.restype = c.tc_avaliar_texto.restype = c.tc_ia_filtrar.restype = ctypes.c_void_p
        self.motor = ctypes.c_void_p(c.tc_abrir(str(ajustes.PALAVRAS).encode()))

    def _le(self, resposta):
        try:
            return json.loads(ctypes.string_at(ctypes.c_void_p(resposta)))
        finally:
            self.c.tc_soltar(ctypes.c_void_p(resposta))

    def avalia(self, antes):
        """A palavra que termina no cursor: inicio, fim, existe, troca, sugestoes, incompleta. None se não há palavra."""
        return self._le(self.c.tc_avaliar_texto(self.motor, antes.encode()))

    def filtra(self, frase, resposta, desfeitas=()):
        """O que aceitar da IA: (trocas, sugestoes), cada uma com inicio, fim, velho e novo."""
        r = self._le(self.c.tc_ia_filtrar(self.motor, frase.encode(), resposta.encode(), " ".join(desfeitas).encode()))
        return r["trocas"], r["sugestoes"]

    def ensina(self, palavra):
        self.c.tc_ensinar(self.motor, palavra.encode())

    def recarrega(self):
        self.c.tc_recarregar(self.motor)


class Acentos:
    """Junta acento e letra com a tabela do sistema: se a tecla de acento passasse, o acento se perderia."""

    LIVRE, ESPERANDO, PRONTO = range(3)

    def __init__(self):
        x = self.x = ctypes.CDLL("libxkbcommon.so.0")
        x.xkb_context_new.restype = x.xkb_compose_table_new_from_locale.restype = ctypes.c_void_p
        x.xkb_compose_state_new.restype = ctypes.c_void_p
        contexto = ctypes.c_void_p(x.xkb_context_new(0))
        tabela = x.xkb_compose_table_new_from_locale(contexto, b"pt_BR.UTF-8", 0)
        if not tabela:  # o ~/.XCompose da pessoa tem erro: fica só a do sistema
            os.environ["XCOMPOSEFILE"] = "/usr/share/X11/locale/pt_BR.UTF-8/Compose"
            tabela = x.xkb_compose_table_new_from_locale(contexto, b"pt_BR.UTF-8", 0)
        self.estado = ctypes.c_void_p(x.xkb_compose_state_new(ctypes.c_void_p(tabela), 0))
        self.pendentes = []

    def _poe(self, tecla):
        self.x.xkb_compose_state_feed(self.estado, tecla)
        return self.x.xkb_compose_state_get_status(self.estado)

    def _texto(self):
        texto = ctypes.create_string_buffer(64)
        self.x.xkb_compose_state_get_utf8(self.estado, texto, len(texto))
        return texto.value.decode()

    def _sozinho(self, acento):
        self.x.xkb_compose_state_reset(self.estado)
        self._poe(acento)
        return self._texto() if self._poe(IBus.KEY_space) == self.PRONTO else ""

    def solta(self):
        self.x.xkb_compose_state_reset(self.estado)
        self.pendentes = []

    def junta(self, tecla):
        """(texto da tecla, já foi consumida). Texto None: acento esperando a letra."""
        letra = IBus.keyval_to_unicode(tecla)
        letra = "" if letra in (0, "\0") else letra
        situacao = self._poe(tecla)
        if situacao == self.LIVRE:
            return letra, False
        if situacao == self.ESPERANDO:
            self.pendentes.append(tecla)
            return None, True
        texto = self._texto()
        if situacao != self.PRONTO:  # não existe essa letra com esse acento
            if letra and letra.isprintable():
                texto = "".join(map(self._sozinho, self.pendentes)) + letra
            elif tecla != IBus.KEY_BackSpace:  # o Backspace só apaga o acento que esperava
                texto = None
        self.solta()
        return (letra, False) if texto is None else (texto, True)


class Janela:
    """Em que programa a pessoa está. Quem conta é um script do KWin; fora do KDE não há como saber."""

    INTERFACE = f"""<node><interface name="{ajustes.NOME}">
        <method name="janela"><arg type="s" direction="in"/><arg type="s" direction="in"/>
            <arg type="b" direction="out"/></method>
        <method name="mouse"/>
        <method name="falha"><arg type="s" direction="out"/></method></interface></node>"""

    def __init__(self):
        self.programa = self.ultimo = self.nome = ""
        self.kwin = self.conta_a_selecao = self.cego = False  # ver `conhece`
        self.mouse = False  # mexeu desde a última tecla, num programa cego
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        interface = Gio.DBusNodeInfo.new_for_xml(self.INTERFACE).interfaces[0]
        self.bus.register_object("/", interface, self.atende, None, None)
        Gio.bus_own_name_on_connection(self.bus, ajustes.NOME, Gio.BusNameOwnerFlags.REPLACE, None, None)
        Gio.bus_watch_name_on_connection(self.bus, "org.kde.KWin", 0, self.kwin_abriu, self.kwin_fechou)

    def atende(self, _bus, _de, _caminho, _interface, metodo, valores, chamada):
        if metodo == "falha":  # quem pergunta é a janela de configurações
            chamada.return_value(GLib.Variant("(s)", (ia.falha[1] if ia.falha else "",)))
            return
        if metodo == "mouse":
            self.mouse = self.cego  # o aviso pode ser ainda da janela anterior
            chamada.return_value(None)
            return
        programa, processo = valores.unpack()
        self.programa = programa.lower().removesuffix(".exe")
        if self.programa not in ("", "plasmashell"):  # clicar no ícone não muda o programa de que o menu fala
            self.ultimo = self.programa
            try:
                self.nome = Gio.DesktopAppInfo.new(f"{programa}.desktop").get_name()
            except TypeError:  # não há esse arquivo
                self.nome = programa.rpartition(".")[2]
        self.conhece(processo)
        chamada.return_value(GLib.Variant("(b)", (self.cego,)))
        if em_foco:
            em_foco.esquece()
            em_foco.mostra_menu()

    def _chama(self, caminho, interface, metodo, *textos):
        valores = GLib.Variant(f"({'s' * len(textos)})", textos)
        return self.bus.call_sync("org.kde.KWin", caminho, interface, metodo, valores, None, 0, 2000).unpack()

    def kwin_abriu(self, *_):
        self.kwin = True
        try:
            self._chama("/Scripting", "org.kde.kwin.Scripting", "unloadScript", ajustes.NOME)
            n = self._chama("/Scripting", "org.kde.kwin.Scripting", "loadScript", str(ajustes.AQUI / "janela.js"),
                            ajustes.NOME)[0]
            self._chama(f"/Scripting/Script{n}", "org.kde.kwin.Script", "run")
        except GLib.Error as erro:
            print("KWin não aceitou o aviso de janela:", erro.message, file=sys.stderr, flush=True)
            GLib.timeout_add_seconds(5, self.kwin_abriu)
        return False

    def kwin_fechou(self, *_):
        self.programa, self.kwin = "", False

    def desligado(self, lista):
        if not self.programa:
            return self.kwin  # menu do sistema, ou o KWin ainda não avisou: na dúvida, não mexe
        return na_lista(self.programa, lista)

    def conhece(self, processo):
        """O que o programa conta da seleção. Trocar sem saber dela apaga o que a pessoa selecionou."""
        try:
            aberto = Path(f"/proc/{processo}/maps").read_text(encoding="utf-8")
        except OSError:
            aberto = ""
        chromium = "chrome_100_percent.pak" in aberto
        self.conta_a_selecao = chromium or "libgtk-4" in aberto  # o Qt corta no parágrafo atual
        self.cego = not chromium and "libQt" not in aberto  # o GTK não avisa quando se seleciona com o mouse
        self.mouse = False


def na_lista(programa, lista):
    return any(fnmatchcase(programa, nome.lower()) for nome in lista)


def acionou(atalho, tecla, estado):
    *segura, nome = atalho.split("+")
    pede = sum(TECLAS[m] for m in segura)
    return tecla == IBus.keyval_from_name(nome) and estado & (ATALHOS | TECLAS["Shift"]) == pede


def sozinha():
    """A IA trabalha sem ninguém pedir. Sem o KWin não dá para saber o programa, e aí ela só atende o atalho."""
    return config["ia"] and config["ia_modo"] != "atalho" and janela.kwin


def aplica_trocas(texto, trocas, sugestoes):
    """O texto com as trocas. As sugestões continuam apontando para as mesmas palavras."""
    for t in reversed(trocas):
        texto = texto[:t["inicio"]] + t["novo"] + texto[t["fim"]:]
        for s in sugestoes:
            if s["inicio"] > t["inicio"]:
                andou = len(t["novo"]) - len(t["velho"])
                s["inicio"], s["fim"] = s["inicio"] + andou, s["fim"] + andou
    return texto


def resume(trocas):
    """O que aparece quando a IA troca, e as palavras em que ela não mexe mais se a pessoa desfizer."""
    mudou = ", ".join(f"{t['velho']} → {t['novo']}" for t in trocas[-4:])
    return f"IA: {mudou}", {p for t in trocas for p in t["velho"].lower().split()}


def so_modifica(tecla):
    """Shift, Ctrl, AltGr, Caps Lock, Num Lock: sozinhas não escrevem nem tiram o cursor do lugar."""
    return 0xFFE1 <= tecla <= 0xFFEE or 0xFE01 <= tecla <= 0xFE13 or tecla in (IBus.KEY_Num_Lock, IBus.KEY_Mode_switch)


class TeclaCerta(IBus.Engine):
    __gtype_name__ = "TeclaCerta"
    deitou = False

    def __init__(self):
        super().__init__()
        self.campo_comum, self.mexendo, self.tecla = True, 0, 0.0
        self.contou = 0  # quantas vezes o programa já mostrou o texto
        self.pausa = self.aviso = self.relogio = 0
        self.tabela, self.opcoes = None, []
        self.esquece()

    # ---- o que o programa conta

    def do_focus_in(self):
        global em_foco
        em_foco = self
        self.esquece()
        self.get_surrounding_text()  # sem este pedido o programa só começa a contar o texto mais tarde
        self.mostra_menu()

    def do_enable(self):
        self.get_surrounding_text()

    def do_focus_out(self):
        global em_foco
        if em_foco == self:
            em_foco = None
        self.esquece()

    def do_reset(self):
        self.fecha()

    def do_set_content_type(self, proposito, dicas):
        self.campo_comum = proposito in CORRIGE_EM and not dicas & ESCONDIDO
        self.esquece()

    def do_set_surrounding_text(self, texto, cursor, ancora):
        IBus.Engine.do_set_surrounding_text(self, texto, cursor, ancora)
        self.contou += 1
        if self.mexendo or not self.frase:
            return  # troca em andamento: o texto passa por estados intermediários
        antes = self.confirmado()
        if antes is not None:
            self.contexto = antes[-80:]
            self.confirma()
        elif time.monotonic() - self.tecla > 0.3:
            self.esquece()  # o cursor saiu do lugar

    def confirmado(self):
        """O texto antes da frase, se o programa mostra que o cursor está logo depois dela."""
        if janela.mouse:
            return None
        texto, cursor, ancora = self.get_surrounding_text()
        antes = texto.get_text()[:cursor]
        if self.frase and cursor == ancora and antes.endswith(self.frase):
            return antes[:-len(self.frase)]
        return None

    # ---- a frase: o que foi digitado desde o último Enter, clique, seta ou troca de campo

    def esquece(self):
        self.frase = self.contexto = ""
        self.marcadas = []  # palavras a trocar: (posição na frase, digitada, certa)
        self.desfazer = None  # (como a frase volta, palavra que a pessoa queria)
        self.a_caminho = False  # entrou texto nosso, e o programa ainda não mostrou a frase toda
        self.recusada = False  # Esc no balão: esta palavra fica como está
        self.enviada = ""  # a última frase que a IA recebeu
        self.pedir = None  # "sozinha" ou "atalho": mandar para a IA assim que o programa mostrar a frase
        self.mudanca = self.desfazer_ia = None  # ver `quando_der`
        self.selecao = None  # o texto e a seleção que a IA está lendo
        self.desfeitas = set()  # palavras em que a IA não mexe mais nesta frase
        if self.relogio:
            GLib.source_remove(self.relogio)
            self.relogio = 0
        self.fecha()

    def ativo(self):
        return self.campo_comum and config["ligado"] and not janela.desligado(config["desligado_em"])

    def reescreve(self, nova, depois=None):
        """`depois` é chamada quando a troca tiver caído no lugar."""
        self.fecha()  # as opções do balão apontam para a frase antiga
        original = self.get_surrounding_text()[0].get_text()
        igual = min(len(os.path.commonprefix([self.frase, nova])), len(self.frase) - 1)
        self.mexendo += 1
        self.a_caminho = True
        self.delete_surrounding_text(igual - len(self.frase), len(self.frase) - igual)
        self.commit_text(IBus.Text.new_from_string(nova[igual:]))
        antiga, self.frase = self.frase, nova
        GLib.timeout_add(CONFERE, self.caiu_no_lugar, original, nova, igual, depois, self.contou, time.monotonic())

    def caiu_no_lugar(self, original, nova, igual, depois, contou, hora):
        """Se a troca caiu longe da frase, porque um clique mudou o cursor sem aviso, devolve o texto de antes.

        Só decide quando o programa mostra o que entrou: ocupado, ele demora, e devolver antes disso embaralha o texto.
        """
        texto, cursor, _ = self.get_surrounding_text()
        antes, resto = texto.get_text()[:cursor], texto.get_text()[cursor:]
        ate_aqui = [self.frase[:n] for n in range(len(nova), len(self.frase) + 1)]  # a pessoa segue digitando
        seguiu = self.frase.startswith(nova)
        mostrou = self.contou > contou
        certo = not seguiu or mostrou and any(map(antes.endswith, ate_aqui))
        errado = not certo and mostrou and any(antes.endswith(f[igual:]) for f in ate_aqui)
        if not certo and not errado and time.monotonic() - hora < DESISTE:
            return True
        self.mexendo -= 1
        if certo or errado and not original.endswith(resto):
            if depois:
                depois()
            self.confirma()
            return False
        if errado:
            original = original[:len(original) - len(resto)]
            comum = len(os.path.commonprefix([original, antes]))
            self.delete_surrounding_text(comum - cursor, cursor - comum)
            self.commit_text(IBus.Text.new_from_string(original[comum:] + self.frase[len(nova):]))
        self.esquece()
        return False

    def marca(self):
        """No espaço: ele passa, e a troca espera o programa mostrar o texto."""
        achada = corretor.avalia(self.contexto + self.frase)
        comeco = achada["inicio"] - len(self.contexto) if achada else -1
        if comeco >= 0 and achada["troca"] and not self.recusada:
            self.marcadas.append((comeco, self.frase[comeco:achada["fim"] - len(self.contexto)], achada["troca"]))

    def confirma(self):
        """O programa mostrou o texto: hora de trocar as palavras marcadas e de mandar a frase para a IA."""
        self.troca_marcadas()
        if self.pedir:
            self.pede(self.pedir)

    def troca_marcadas(self):
        antes = self.confirmado() if self.marcadas and not acentos.pendentes else None
        if antes is None:
            return
        marcadas, self.marcadas = self.marcadas, []
        if antes[-1:].isalnum():  # a primeira palavra já tinha letras antes do clique: está pela metade
            marcadas = [m for m in marcadas if m[0]]
        if not marcadas:
            return
        nova, (posicao, digitada, certa) = self.frase, marcadas[-1]
        resto = self.frase[posicao + len(digitada):]
        for comeco, errada, boa in reversed(marcadas):
            nova = nova[:comeco] + boa + nova[comeco + len(errada):]
        self.reescreve(nova)
        if not any(map(str.isalnum, resto)):
            self.desfazer = (nova.removesuffix(certa + resto) + digitada + resto, digitada)

    # ---- o balão

    def fecha(self):
        if self.pausa:
            GLib.source_remove(self.pausa)
            self.pausa = 0
        if self.tabela:
            self.hide_lookup_table()
        self.tabela, self.escolhendo = None, False

    def mostra(self, parou=False):
        self.fecha()
        achada = corretor.avalia(self.contexto + self.frase) if self.frase and not self.recusada else None
        comeco = achada["inicio"] - len(self.contexto) if achada else -1
        if comeco < 0 or achada["existe"] or not achada["sugestoes"]:
            return False
        if achada["incompleta"] and not parou:
            self.pausa = GLib.timeout_add(int(PARADO * 1000), self.mostra, True)
            return False
        fim = achada["fim"] - len(self.contexto)
        self.abre_balao([(comeco, fim, sugestao, sugestao) for sugestao in achada["sugestoes"]])
        return False

    def abre_balao(self, opcoes, marca=""):
        """`opcoes`: (começo e fim na frase, texto que entra, texto que aparece)."""
        self.opcoes = opcoes
        self.tabela = IBus.LookupTable.new(len(opcoes), 0, False, True)
        self.tabela.set_orientation(IBus.Orientation.HORIZONTAL)
        for *_, mostra in opcoes:
            self.tabela.append_candidate(IBus.Text.new_from_string(mostra))
            self.tabela.append_label(IBus.Text.new_from_string(marca))  # vazio, apareceria "1.", que não é tecla daqui
        if not TeclaCerta.deitou:  # ao passar para a horizontal o painel perde os rótulos: o 1º balão vai duas vezes
            TeclaCerta.deitou = True
            self.tabela.set_cursor_visible(True)  # sem alguma diferença ele junta os dois envios num só
            self.update_lookup_table(self.tabela, True)
            self.tabela.set_cursor_visible(False)
        self.update_lookup_table(self.tabela, True)

    def no_balao(self, tecla):
        """Teclas do balão aberto. Tab fica de fora: ele vai ao próximo campo."""
        if tecla == IBus.KEY_Escape:
            self.fecha()
            self.recusada = True
            for comeco, fim, *_ in self.opcoes:
                self.desfeitas.update(self.frase[comeco:fim].lower().split())
            return True
        if not self.escolhendo:
            if tecla != IBus.KEY_Down:
                return False
            self.escolhendo = True
            self.tabela.set_cursor_visible(True)
        elif tecla in (IBus.KEY_Down, IBus.KEY_Right):
            self.tabela.cursor_down()
        elif tecla in (IBus.KEY_Up, IBus.KEY_Left):
            self.tabela.cursor_up()
        elif tecla in (IBus.KEY_Return, IBus.KEY_KP_Enter, IBus.KEY_space):
            self.escolhe(self.tabela.get_cursor_pos())
            return tecla != IBus.KEY_space
        else:
            return False
        self.update_lookup_table(self.tabela, True)
        return True

    def escolhe(self, i):
        if i < len(self.opcoes) and self.confirmado() is not None:
            comeco, fim, nova, _ = self.opcoes[i]
            self.reescreve(self.frase[:comeco] + nova + self.frase[fim:])
            self.digitou()
        else:
            self.fecha()
            self.avisa("Não deu para trocar: este programa não mostra o texto ao corretor")

    def do_candidate_clicked(self, i, _botao, _estado):
        if self.tabela:
            janela.mouse = False  # aqui ele mexeu para clicar no balão
            self.escolhe(i)

    def avisa(self, texto, desfaz=None):
        """Mostra por 3 s, no lugar do balão. Nesse tempo o atalho da IA desfaz a troca."""
        if self.aviso:
            GLib.source_remove(self.aviso)
        if desfaz:
            texto += f"   ({config['ia_atalho']} desfaz)"
        self.update_auxiliary_text(IBus.Text.new_from_string(texto), True)
        self.aviso, self.desfazer_ia = GLib.timeout_add(3000, self.cala), desfaz

    def cala(self):
        self.aviso, self.desfazer_ia = 0, None
        self.hide_auxiliary_text()
        return False

    # ---- a IA

    def digitou(self, espaco=False):
        """A frase mudou. A IA lê numa pausa ou a cada 6 palavras."""
        if self.relogio:
            GLib.source_remove(self.relogio)
        self.relogio = GLib.timeout_add(PAUSA, self.pausou) if sozinha() else 0
        if self.relogio and espaco and len(self.frase.split()) - len(self.enviada.split()) >= PALAVRAS:
            self.pede()

    def pausou(self):
        self.relogio = 0
        self.pede()
        return False

    def pede(self, quem="sozinha"):
        """Manda a frase, mas só a que o programa mostra: onde não dá para trocar, nada é enviado."""
        self.pedir = None
        if quem == "sozinha" and (len(self.frase.split()) < 3 or self.frase == self.enviada):
            return
        antes = None if self.marcadas or self.mexendo else self.confirmado()
        if antes is None:
            self.pedir = quem
            return
        texto, cursor, _ = self.get_surrounding_text()
        if self.frase[-1:].isalnum() and texto.get_text()[cursor:cursor + 1].isalnum():
            return  # escrevendo no meio de uma palavra
        # A primeira palavra já tinha letras antes do clique: vai só o que vem depois dela.
        comeco = self.frase.find(" ") + 1 if antes[-1:].isalnum() else 0
        self.enviada = self.frase
        ia.pede(self.frase[comeco:], partial(self.respondeu, quem, self.frase, comeco))

    def respondeu(self, quem, enviada, comeco, inicio, resposta):
        comeco += inicio
        trocas, sugestoes = corretor.filtra(enviada[comeco:], resposta, self.desfeitas)
        if quem == "sozinha" and config["ia_modo"] == "sugere":
            trocas, sugestoes = [], sorted(trocas + sugestoes, key=lambda s: s["inicio"])
        nova = enviada[:comeco] + aplica_trocas(enviada[comeco:], trocas, sugestoes)
        opcoes = [(comeco + s["inicio"], comeco + s["fim"], s["novo"], f"{s['velho']} → {s['novo']}")
                  for s in sugestoes[-3:]]
        if trocas or opcoes:
            aviso, velhas = resume(trocas) if trocas else ("", None)
            self.quando_der(enviada, nova, partial(self.mostra_ia, aviso, (nova, enviada, velhas), opcoes))
        elif quem == "atalho" and self.frase.startswith(enviada):
            self.avisa("IA: nada para corrigir")

    def mostra_ia(self, aviso, desfaz, opcoes):
        if aviso:
            self.avisa(aviso, desfaz)
        if self.tabela or time.monotonic() - self.tecla < PARADO:
            return
        if opcoes:
            self.abre_balao(opcoes, "IA")
        else:
            self.mostra(parou=True)  # o balão da última palavra fechou na troca

    def quando_der(self, de, para, depois):
        """Troca o começo da frase, `de`, por `para`: nunca no meio de uma palavra nem sem o programa confirmar."""
        esperando, self.mudanca = self.mudanca, (de, para, depois, time.monotonic())
        if not esperando:
            GLib.timeout_add(20, self.tenta)

    def tenta(self):
        if not self.mudanca:
            return False
        (de, para, depois, hora), agora = self.mudanca, time.monotonic()
        if not self.frase.startswith(de) or agora - hora > VALIDADE:
            self.mudanca = None
            if sozinha() and not self.relogio:  # com o relógio andando, a frase nova já vai na próxima pausa
                self.pede()
            return False
        ocupado = self.escolhendo or self.frase[-1:].isalnum() and agora - self.tecla < PARADO
        if ocupado or self.marcadas or self.mexendo or acentos.pendentes or self.confirmado() is None:
            return True
        self.mudanca = self.desfazer = None
        sobra = self.frase[len(de):]
        if para == de:
            depois()
        else:
            self.reescreve(para + sobra, depois)
        if not sobra:
            self.enviada = self.frase
        return False

    def atalho_ia(self):
        """Desfaz a última troca da IA; senão, corrige a seleção ou a frase. False se não há o que corrigir."""
        texto, cursor, ancora = self.em_volta()
        if cursor == ancora and not self.frase.strip():
            return False
        # Sem o KWin não se sabe do mouse: na dúvida, a frase só vale enquanto não dá tempo de usar um.
        tarde = not janela.kwin and time.monotonic() - self.tecla > 1.5
        if janela.mouse or tarde and cursor == ancora and not self.desfazer_ia:
            self.avisa(f"IA: neste programa, aperte {config['ia_atalho']} logo depois de digitar")
            return True
        if self.desfazer_ia:
            (nova, original, velhas), self.desfazer_ia = self.desfazer_ia, None
            self.desfeitas |= velhas
            self.quando_der(nova, original, partial(self.avisa, "IA: troca desfeita"))
            return True
        if cursor != ancora:
            escolhido = texto[min(cursor, ancora):max(cursor, ancora)]
            na_ponta = ancora in (0, len(texto)) and "\n" not in texto
            if len(escolhido) > MAIOR_FRASE or na_ponta and not janela.conta_a_selecao:
                self.avisa("IA: selecione um trecho menor, dentro da linha")
            else:
                self.selecao = texto, cursor, ancora
                ia.pede(escolhido, partial(self.respondeu_selecao, self.selecao))
            return True
        self.pede("atalho")
        return True

    def em_volta(self):
        texto, cursor, ancora = self.get_surrounding_text()
        return texto.get_text(), cursor, ancora

    def respondeu_selecao(self, antes, inicio, resposta):
        if self.selecao is not antes or janela.mouse or self.em_volta() != antes:
            return  # a pessoa já mudou a seleção
        texto, cursor, ancora = antes
        comeco, fim = sorted((cursor, ancora))
        original = texto[comeco:fim]
        trocas, _ = corretor.filtra(original[inicio:], resposta)
        if not trocas:
            self.avisa("IA: nada para corrigir")
            return
        self.esquece()
        nova = self.frase = original[:inicio] + aplica_trocas(original[inicio:], trocas, [])
        aviso, velhas = resume(trocas)
        self.mexendo += 1
        self.commit_text(IBus.Text.new_from_string(nova))  # entra no lugar da seleção
        GLib.timeout_add(CONFERE, self.entrou, aviso, (nova, original, velhas))

    def entrou(self, aviso, desfaz):
        """O GTK 4 volta a mostrar só a linha do cursor. Se a troca pegou várias, lá quem desfaz é o Ctrl+Z."""
        self.mexendo -= 1
        if self.confirmado() is None:
            self.esquece()
            desfaz = None
        self.avisa(aviso, desfaz)
        return False

    # ---- o menu do ícone

    def mostra_menu(self):
        ligado = config["ligado"]
        if not ligado:
            situacao, simbolo = "Em pausa", "||"
        elif not config["ia"]:
            situacao, simbolo = "Corrigindo sem internet", "TC"
        elif ia.falha:
            situacao, simbolo = ia.falha[1].split(". ")[0], "IA!"  # o que fazer está nas configurações
        else:
            situacao, simbolo = "Corrigindo com a IA", "IA"
        itens = IBus.PropList()

        def item(nome, texto, marcado=None, usavel=True):
            tipo = IBus.PropType.NORMAL if marcado is None else IBus.PropType.TOGGLE
            novo = IBus.Property.new(nome, tipo, IBus.Text.new_from_string(texto), "", IBus.Text.new_from_string(""),
                                     usavel, True, IBus.PropState(bool(marcado)), None)
            itens.append(novo)
            return novo

        # O painel escreve no ícone o símbolo do item que tecla-certa.xml aponta: InputMode.
        item("InputMode", situacao, usavel=False).set_symbol(IBus.Text.new_from_string(simbolo))
        item("ligado", "Corrigir enquanto digito", ligado)
        if janela.ultimo:
            item("programa", f"Corrigir em {janela.nome}", not na_lista(janela.ultimo, config["desligado_em"]))
        item("configuracoes", "Configurações…")
        self.register_properties(itens)

    def do_property_activate(self, nome, _estado):
        if nome == "ligado":
            self.pausa_ou_volta()
        elif nome == "programa":
            lista, programa = config["desligado_em"], janela.ultimo
            sem_ele = [n for n in lista if not na_lista(programa, [n])]
            ajustes.grava(desligado_em=sem_ele if sem_ele != lista else lista + [programa])
        elif nome == "configuracoes":
            Gio.Subprocess.new([str(ajustes.AQUI / "tecla-certa")], Gio.SubprocessFlags.NONE)

    def pausa_ou_volta(self):
        ligado = not config["ligado"]
        ajustes.grava(ligado=ligado)
        mudaram_ajustes()
        self.avisa("Tecla Certa ligado" if ligado else "Tecla Certa em pausa")

    # ---- as teclas

    def do_process_key_event(self, tecla, _codigo, estado):
        if estado & SOLTOU or so_modifica(tecla):
            return False
        if self.campo_comum and acionou(config["atalho"], tecla, estado):
            self.pausa_ou_volta()
            return True
        if config["ia"] and acionou(config["ia_atalho"], tecla, estado) and self.ativo() and self.atalho_ia():
            return True
        mouse, janela.mouse = janela.mouse, False  # com a tecla, o programa volta a contar
        self.tecla, self.selecao = time.monotonic(), None
        if estado & ATALHOS:
            acentos.solta()
            self.esquece()
            return False
        if self.tabela and not mouse and not acentos.pendentes and self.no_balao(tecla):
            return True
        texto, consumida = acentos.junta(tecla)
        if consumida and texto:
            self.commit_text(IBus.Text.new_from_string(texto))
        if texto is None or not self.ativo():
            return consumida
        desfazer, self.desfazer = self.desfazer, None
        if consumida and not texto:
            return True
        if tecla == IBus.KEY_BackSpace:
            if desfazer and not mouse and (self.mexendo or self.confirmado() is not None):
                volta, digitada = desfazer
                self.reescreve(volta)
                corretor.ensina(digitada)
                self.avisa(f"“{digitada}” não será mais trocada")
                return True
            self.frase = self.frase[:-1]
            self.marcadas = [m for m in self.marcadas if m[0] + len(m[1]) < len(self.frase)]
        elif not texto or not texto.isprintable():  # Enter, Tab, seta
            self.esquece()
            return False
        else:
            if texto == " ":
                self.marca()
                if len(self.frase) > MAIOR_FRASE and not self.marcadas:
                    self.frase = self.frase[-MAIOR_FRASE // 2:].partition(" ")[2]
                    self.enviada = ""
            if self.a_caminho and not self.mexendo and self.confirmado() is not None:
                self.a_caminho = False
            self.frase += texto
            if self.a_caminho and not consumida:  # como tecla, a letra poderia passar na frente do que está a caminho
                self.commit_text(IBus.Text.new_from_string(texto))
                consumida = True
        if texto == " ":
            self.recusada = False
            self.fecha()
        else:
            self.mostra()
        self.digitou(texto == " ")
        return consumida


def mostra_situacao():
    if em_foco:
        em_foco.mostra_menu()


def mudaram_ajustes(*_):
    """O vigia chama também quando a mudança foi do próprio motor: aí a frase em andamento continua."""
    global config
    antes, config = config, ajustes.le()
    ia.fecha()  # mesmo com os ajustes iguais, a chave pode ser outra
    if em_foco and config != antes:
        em_foco.esquece()
    mostra_situacao()


def principal():
    global config, corretor, acentos, janela, ia, em_foco
    config, corretor, acentos, ia, em_foco = ajustes.le(), Corretor(), Acentos(), Ia(mostra_situacao), None
    for _ in range(100):
        bus = IBus.Bus()
        if bus.is_connected():
            break
        time.sleep(0.1)
    else:
        sys.exit("o IBus não respondeu")
    janela = Janela()
    vigias = []
    for arquivo, avisa in (ajustes.ARQUIVO, mudaram_ajustes), (ajustes.PALAVRAS, lambda *_: corretor.recarrega()):
        arquivo.parent.mkdir(parents=True, exist_ok=True)
        vigias.append(Gio.File.new_for_path(str(arquivo)).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None))
        vigias[-1].connect("changed", avisa)
    fabrica = IBus.Factory.new(bus.get_connection())
    fabrica.add_engine(ajustes.MOTOR, GObject.type_from_name("TeclaCerta"))
    bus.request_name("org.freedesktop.IBus.TeclaCerta", 0)
    bus.connect("disconnected", lambda _: IBus.quit())
    IBus.main()


if __name__ == "__main__":
    principal()
