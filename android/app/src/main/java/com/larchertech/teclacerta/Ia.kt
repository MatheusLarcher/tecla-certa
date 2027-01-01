// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import helium314.keyboard.latin.LatinIME
import helium314.keyboard.latin.R
import helium314.keyboard.latin.inputlogic.InputLogic
import helium314.keyboard.latin.settings.Settings
import helium314.keyboard.latin.utils.prefs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Sem tecla, para mexer na palavra que está no cursor. */
private const val PARADO = 400L
/** Sem tecla, para a IA ler a frase. */
private const val PAUSA = 600L
/** Ou a cada tantas palavras, para quem não faz pausa. */
private const val PALAVRAS = 6
/** Depois disso a resposta da IA não entra mais. */
private const val VALIDADE = 6000L
private const val AVISO = 3000L
/** Quanto fica o botão de desfazer. */
private const val DESFAZER = 10_000L
private const val MAIOR_FRASE = 600

/**
 * Quando a IA lê a frase, quando troca, o aviso e o desfazer. As regras são as do PC (`windows/src/logica.rs`): o que
 * sai do aparelho e o que entra da resposta quem decide é o motor. Tudo na linha principal, menos a rede.
 */
class Ia(private val teclado: LatinIME, private val logica: InputLogic) {
    /** Um pedaço da frase e o que entra no lugar. */
    private class Mudanca(val inicio: Int, val fim: Int, val velho: String, val novo: String) {
        fun anda(letras: Int) = Mudanca(inicio + letras, fim + letras, velho, novo)
        override fun toString() = "$velho → $novo"
    }

    private class Desfaz(val nova: String, val original: String, val velhas: Set<String>) {
        /** O que o corretor aprendeu com estas trocas. */
        var aprendidas = emptyList<String>()
    }

    /** Troca o começo da frase, [de], por [para], assim que der. [ja]: a pessoa pediu, e não espera ela terminar a palavra. */
    private class Mudar(val de: String, val para: String, val ja: Boolean, val aviso: String? = null,
                        val desfaz: Desfaz? = null, val sugestoes: List<Mudanca> = emptyList(), val trocas: List<Mudanca> = emptyList()) {
        val desde = SystemClock.uptimeMillis()
    }

    private val conexao = logica.mConnection
    private val escopo = MainScope()
    private val relogio = Handler(Looper.getMainLooper())
    private val naPausa = Runnable { pede(false) }
    private val quandoParar = Runnable { tenta() }
    private val passouOAviso = Runnable { cala(); sugere() }
    private val passouODesfazer = Runnable { esqueceDesfazer() }
    private var avisando = false

    /** A frase vai deste lugar do campo até o cursor: é o que foi digitado desde o último Enter, toque ou troca de campo. */
    private var comeco = 0
    private var enviada = ""
    private var pedido: Job? = null
    private var mudar: Mudar? = null
    private var desfaz: Desfaz? = null
    /** A frase e o que a IA só sugere nela. */
    private var sugestoes: Pair<String, List<Mudanca>>? = null
    /** Palavras em que a IA não mexe mais nesta frase. */
    private val desfeitas = HashSet<String>()
    private var ultimaTecla = 0L

    fun fecha() {
        pedido?.cancel()
        relogio.removeCallbacksAndMessages(null)
    }

    /** O campo é outro, ou o cursor foi para outro lugar. */
    fun recomeca() {
        fecha()
        comeco = conexao.expectedSelectionEnd
        enviada = ""
        mudar = null
        sugestoes = null
        desfeitas.clear()
        esqueceDesfazer()
        cala()
    }

    /** A pessoa digitou, apagou ou escolheu uma sugestão. */
    fun mudouOTexto(espaco: Boolean) {
        ultimaTecla = SystemClock.uptimeMillis()
        relogio.removeCallbacks(naPausa)
        if (sugestoes != null) {
            sugestoes = null
            if (!avisando) cala()
        }
        val frase = frase() ?: return
        if (frase.endsWith('\n')) return recomeca()
        if (mudar != null) tenta()
        if (!sozinha()) return
        relogio.postDelayed(naPausa, PAUSA)
        if (espaco && palavras(frase) >= palavras(enviada) + PALAVRAS) pede(false)
    }

    /** A pessoa desfez uma troca do corretor: nesta frase a IA também não mexe nela. */
    fun deixa(palavras: String) {
        desfeitas += palavras.lowercase().split(' ', '\u00a0')
    }

    /** O botão da barra: desfaz a última troca da IA; senão, corrige a seleção ou a frase. */
    fun botao() {
        val desfaz = desfaz
        if (desfaz != null) return desfaz(desfaz)
        if (!trabalha()) return avisa(texto(R.string.tc_ia_campo))
        val selecao = conexao.getSelectedText(0)?.toString()
        if (!selecao.isNullOrBlank()) return corrigeSelecao(selecao)
        if (frase().isNullOrBlank()) { // nada digitado agora: vale a linha em que o cursor está
            val antes = conexao.getTextBeforeCursor(MAIOR_FRASE, 0)?.toString().orEmpty()
            comeco = conexao.expectedSelectionEnd - (antes.length - 1 - antes.lastIndexOf('\n'))
        }
        pede(true)
    }

    private fun trabalha(): Boolean {
        val ajustes = Settings.getValues()
        val campo = ajustes.mInputAttributes
        return Ajustes.ia(teclado.prefs()) && Corretor.vale(ajustes.mLocale) && campo.mShouldShowSuggestions && !ajustes.mIncognitoModeEnabled
            && !Ajustes.parado(teclado.prefs(), campo.mTargetApplicationPackageName) && teclado.barraDeSugestoes() != null
    }

    /** Sem ninguém pedir, ela só trabalha onde o corretor também troca. */
    private fun sozinha() = Settings.getValues().mAutoCorrectEnabled && Ajustes.modo(teclado.prefs()) != Ajustes.BOTAO && trabalha()

    private fun frase(): String? {
        val cursor = conexao.expectedSelectionEnd
        if (!conexao.isCursorPositionKnown || conexao.hasSelection()) return null
        comeco = comeco.coerceIn(0, cursor) // apagou além do começo
        val frase = conexao.getTextBeforeCursor(cursor - comeco, 0)?.toString() ?: return null
        if (frase.length <= MAIOR_FRASE) return frase
        val metade = frase.length - MAIOR_FRASE / 2
        val corte = (frase.indexOf(' ', metade) + 1).takeIf { it > 0 } ?: metade
        comeco = cursor - (frase.length - corte)
        enviada = ""
        return frase.substring(corte)
    }

    private fun pede(pediram: Boolean) {
        val frase = frase() ?: return
        if (!pediram && (palavras(frase) < 3 || frase == enviada || Chamada.falha?.soOutraChave == true || !sozinha())) return
        if (frase.isBlank()) return avisa(texto(R.string.tc_ia_nada))
        val antes = conexao.getTextBeforeCursor(frase.length + 1, 0)
        val noMeio = conexao.getTextAfterCursor(1, 0)?.firstOrNull()?.isLetterOrDigit() == true && frase.last().isLetterOrDigit()
        if (!pediram && noMeio) return
        // A primeira palavra já tinha letras antes do toque: vai só o que vem depois dela.
        val pelaMetade = antes != null && antes.length > frase.length && antes.first().isLetterOrDigit()
        val inicio = if (pelaMetade) frase.indexOf(' ') + 1 else 0
        if (pediram) avisa(texto(R.string.tc_ia_lendo))
        enviada = frase
        chama(frase.substring(inicio), pediram) { resposta ->
            val (trocas, sugestoes) = le(frase, inicio, resposta, pediram)
            val nova = aplica(frase, trocas)
            if (trocas.isEmpty() && sugestoes.isEmpty()) {
                if (pediram) avisa(texto(R.string.tc_ia_nada))
                return@chama
            }
            if (pediram) cala()
            quandoDer(Mudar(frase, nova, false, aviso(trocas), Desfaz(nova, frase, velhas(trocas)).takeIf { trocas.isNotEmpty() },
                sugestoes.map { s -> s.anda(trocas.filter { it.inicio < s.inicio }.sumOf { it.novo.length - (it.fim - it.inicio) }) }.takeLast(3), trocas))
        }
    }

    private fun chama(trecho: String, pediram: Boolean, responde: (Resposta) -> Unit) {
        pedido?.cancel() // a frase andou: só a última resposta interessa
        pedido = escopo.launch {
            val falhava = Chamada.falha
            try {
                responde(withContext(Dispatchers.IO) { Chamada.corrige(teclado, trecho) })
            } catch (e: FalhaDaIa) {
                val oQueFazer = if (e.falha.soOutraChave) R.string.tc_ver to { teclado.abreConfiguracoesDaIa() } else null
                if (pediram || e.falha != falhava) avisa(texto(e.falha.resumo), oQueFazer?.first, oQueFazer?.second)
            }
            teclado.barraDeSugestoes()?.atualizaBotaoDaIa()
        }
    }

    /** O que entra sozinho e o que só aparece como sugestão, no lugar que ocupam em [frase]. */
    private fun le(frase: String, inicio: Int, resposta: Resposta, pediram: Boolean): Pair<List<Mudanca>, List<Mudanca>> {
        val enviado = frase.offsetByCodePoints(inicio, resposta.inicio)
        val revisao = JSONObject(Motor.filtra(frase.substring(enviado), resposta.texto, desfeitas.joinToString(" ")))
        fun lista(json: JSONArray) = List(json.length()) {
            val m = json.getJSONObject(it)
            Mudanca(frase.offsetByCodePoints(enviado, m.getInt("inicio")), frase.offsetByCodePoints(enviado, m.getInt("fim")),
                m.getString("velho"), m.getString("novo"))
        }
        val (trocas, sugestoes) = lista(revisao.getJSONArray("trocas")) to lista(revisao.getJSONArray("sugestoes"))
        val todas = (trocas + sugestoes).sortedBy { it.inicio }
        return if (pediram || Ajustes.modo(teclado.prefs()) == Ajustes.SOZINHA) todas to emptyList() else emptyList<Mudanca>() to todas
    }

    private fun aplica(frase: String, trocas: List<Mudanca>) =
        trocas.foldRight(frase) { t, texto -> texto.replaceRange(t.inicio, t.fim, t.novo) }

    /** O que a IA corrigiu uma vez o corretor passa a corrigir sozinho. Devolve o que ele aprendeu a trocar. */
    private fun aprende(nova: String, trocas: List<Mudanca>): List<String> {
        var andou = 0
        return trocas.map {
            val inicio = it.inicio + andou
            andou += it.novo.length - (it.fim - it.inicio)
            Motor.aprendeDaIa(nova.substring(0, inicio), it.velho, it.novo, nova.substring(inicio + it.novo.length))
        }.filter { it.isNotEmpty() }
    }

    private fun aviso(trocas: List<Mudanca>) =
        if (trocas.isEmpty()) null else teclado.getString(R.string.tc_ia_trocou, trocas.takeLast(4).joinToString(", "))

    private fun velhas(trocas: List<Mudanca>) = trocas.flatMapTo(HashSet()) { it.velho.lowercase().split(' ') }

    private fun quandoDer(nova: Mudar) {
        mudar = nova
        tenta()
    }

    /** Nunca no meio de uma palavra, nem sem o campo confirmar que o texto é o que foi lido. */
    private fun tenta() {
        val m = mudar ?: return
        val frase = frase()
        relogio.removeCallbacks(quandoParar)
        if (frase == null || !frase.startsWith(m.de) || SystemClock.uptimeMillis() - m.desde > VALIDADE) {
            mudar = null
            return
        }
        val falta = ultimaTecla + PARADO - SystemClock.uptimeMillis()
        if (!m.ja && falta > 0 && frase.last().isLetterOrDigit()) {
            relogio.postDelayed(quandoParar, falta)
            return
        }
        mudar = null
        if (m.de != m.para) {
            if (!logica.troca(frase, m.para + frase.substring(m.de.length))) return
            if (logica.composingLength == 0) teclado.mHandler.postResumeSuggestions(false)
            val aprendidas = aprende(m.para + frase.substring(m.de.length), m.trocas)
            m.desfaz?.aprendidas = aprendidas
        }
        if (frase.length == m.de.length) {
            enviada = m.para
            if (m.sugestoes.isNotEmpty()) sugestoes = m.para to m.sugestoes
        }
        if (m.desfaz != null) ofereceDesfazer(m.aviso!!, m.desfaz)
        else if (m.aviso != null) return avisa(m.aviso)
        sugere()
    }

    private fun ofereceDesfazer(aviso: String, volta: Desfaz) {
        desfaz = volta
        relogio.removeCallbacks(passouODesfazer)
        relogio.postDelayed(passouODesfazer, DESFAZER)
        teclado.barraDeSugestoes()?.mostraDesfazer(teclado.getString(R.string.tc_ia_desfazer, aviso)) { desfaz(volta) }
    }

    private fun esqueceDesfazer() {
        relogio.removeCallbacks(passouODesfazer)
        desfaz = null
        teclado.barraDeSugestoes()?.mostraDesfazer(null, null)
    }

    private fun desfaz(volta: Desfaz) {
        esqueceDesfazer()
        sugestoes = null
        desfeitas += volta.velhas
        volta.aprendidas.forEach { Motor.esqueceConserto(it) }
        quandoDer(Mudar(volta.nova, volta.original, true, texto(R.string.tc_ia_desfeita)))
    }

    private fun corrigeSelecao(selecao: String) {
        if (selecao.length > MAIOR_FRASE || selecao.any { it.isISOControl() }) return avisa(texto(R.string.tc_ia_selecao))
        avisa(texto(R.string.tc_ia_lendo))
        chama(selecao, true) { resposta ->
            val (trocas) = le(selecao, 0, resposta, true)
            if (conexao.getSelectedText(0)?.toString() != selecao) return@chama cala()
            if (trocas.isEmpty()) return@chama avisa(texto(R.string.tc_ia_nada))
            val inicio = conexao.expectedSelectionStart
            val nova = aplica(selecao, trocas)
            conexao.commitText(nova, 1)
            recomeca()
            comeco = inicio
            enviada = nova
            val volta = Desfaz(nova, selecao, velhas(trocas))
            volta.aprendidas = aprende(nova, trocas)
            cala()
            ofereceDesfazer(aviso(trocas)!!, volta)
        }
    }

    /** O que ela só sugere fica na barra até a próxima tecla. */
    private fun sugere() {
        val (frase, lista) = sugestoes ?: return
        if (frase != frase()) {
            sugestoes = null
            return
        }
        teclado.barraDeSugestoes()?.mostraRecado(lista.map { it.toString() }, null) { i ->
            val m = lista[i]
            cala()
            quandoDer(Mudar(frase, frase.replaceRange(m.inicio, m.fim, m.novo), true, trocas = listOf(m)))
        }
    }

    /** Por 3 segundos, em cima das sugestões. Um toque em qualquer lugar dele faz a [acao]. */
    fun avisa(texto: String, acao: Int? = null, toque: (() -> Unit)? = null) {
        avisando = true
        relogio.removeCallbacks(passouOAviso)
        relogio.postDelayed(passouOAviso, AVISO)
        teclado.barraDeSugestoes()?.mostraRecado(listOf(texto), acao?.let(::texto)) { cala(); toque?.invoke() }
    }

    private fun cala() {
        relogio.removeCallbacks(passouOAviso)
        avisando = false
        teclado.barraDeSugestoes()?.tiraRecado()
    }

    private fun texto(id: Int) = teclado.getString(id)

    private fun palavras(texto: String) = texto.split(' ', '\n').count { it.isNotEmpty() }
}
