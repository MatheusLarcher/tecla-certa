"""Conversa do motor com a IA, pelo auxiliar em Rust (pasta ia/). Ele só abre no primeiro pedido, com a IA ligada.

Com a conta Claude ligada, quem responde é o auxiliar da conta, que recebe o token dela no lugar da chave.
"""
import json
import threading

from gi.repository import Gio, GLib

import ajustes
import cofre

SEM_VOLTA = ("chave", "workspace")  # só outra chave resolve: até lá, nada é enviado


class Ia:
    def __init__(self, mudou):
        self.mudou = mudou  # chamada quando `falha` muda
        self.falha = None  # (nome, explicação) do último pedido
        self.entrada, self.vez = None, 0
        self.fecha()

    def fecha(self):
        """Os ajustes ou a chave mudaram. O próximo pedido lê a chave de novo."""
        if self.entrada:
            self.entrada.close_async(GLib.PRIORITY_DEFAULT)
        self.vez += 1  # o que ainda estiver a caminho não vale mais
        self.numero, self.pedidos = 0, {}
        self.entrada, self.abrindo, self.fila = None, False, ""
        self.falhou(None)

    def falhou(self, falha):
        if falha != self.falha:
            self.falha = falha
            self.mudou()

    def pede(self, frase, responde):
        """`responde(inicio, texto)` só é chamada se der certo."""
        if self.falha and self.falha[0] in SEM_VOLTA:
            return
        self.numero += 1
        self.pedidos[self.numero] = responde
        linha = json.dumps({"id": self.numero, "frase": frase}) + "\n"
        if self.entrada:
            self.manda(linha)
            return
        self.fila = linha  # enquanto o cofre não abre, vale só o último pedido
        if not self.abrindo:
            self.abrindo = True
            threading.Thread(target=self.le_chave, args=(self.vez, ajustes.usa_conta()), daemon=True).start()

    def le_chave(self, vez, conta):
        """Fora da linha principal: com o cofre trancado, o sistema pede a senha dele, e a digitação não pode parar."""
        try:
            with cofre.abre(cofre.CONTA if conta else cofre.CHAVE) as c:
                chave = c.le()
        except (OSError, GLib.Error):
            chave = None
        GLib.idle_add(self.abre, vez, conta, chave)

    def abre(self, vez, conta, chave):
        if vez != self.vez:
            return False
        self.abrindo = False
        if not chave:
            falta = "Falta entrar na conta Claude." if conta else "Falta gravar a chave da IA."
            self.falhou(("chave", "O cofre de senhas não abriu." if chave is None else falta))
            return False
        programa = str(ajustes.CONTA_CLAUDE if conta else ajustes.AQUI / "tecla-certa-ia")
        try:
            auxiliar = Gio.Subprocess.new([programa], Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE)
        except GLib.Error:
            self.falhou(("servico", "O auxiliar da IA não abriu."))
            return False
        self.entrada = auxiliar.get_stdin_pipe()
        self.espera(Gio.DataInputStream.new(auxiliar.get_stdout_pipe()), self.vez)
        self.manda(f"{chave}\n{self.fila}")
        return False

    def manda(self, linhas):
        try:
            self.entrada.write_all(linhas.encode(), None)
        except GLib.Error:
            pass  # o auxiliar caiu: `chegou` recebe o fim da saída

    def espera(self, saida, vez):
        saida.read_line_async(GLib.PRIORITY_DEFAULT, None, self.chegou, vez)

    def chegou(self, saida, resultado, vez):
        linha = saida.read_line_finish_utf8(resultado)[0]
        if vez != self.vez:
            return
        if linha is None:
            self.fecha()
            self.falhou(("servico", "O auxiliar da IA fechou sozinho."))
            return
        self.espera(saida, vez)
        r = json.loads(linha)
        responde = self.pedidos.pop(r["id"], None)
        if "erro" in r:
            self.falhou((r["erro"], r["motivo"]))
        else:
            self.falhou(None)
            if responde:
                responde(r["inicio"], r["resposta"])
