// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import helium314.keyboard.latin.SuggestedWords.SuggestedWordInfo
import helium314.keyboard.latin.dictionary.Dictionary
import helium314.keyboard.latin.settings.Settings
import org.json.JSONObject
import java.text.Normalizer
import java.util.Locale

/** O que o motor achou da palavra que termina um texto. */
class Avaliacao(
    val palavra: String,
    /** A pontuação colada nela. */
    val depois: String,
    /** Está no dicionário, foi ensinada ou é algo em que o corretor não mexe. */
    val existe: Boolean,
    /** O que entra sozinho no espaço. */
    val troca: String?,
    private val sugestoes: List<String>,
    private val incompleta: Boolean,
) {
    /** As do motor corrigem; as do teclado completam a palavra. */
    fun junta(doTeclado: Collection<SuggestedWordInfo>): List<SuggestedWordInfo> {
        val inicio = semAcento(palavra)
        val completam = doTeclado.filter {
            it.isEmoji || it.mSourceDict.mDictType != Dictionary.TYPE_MAIN || semAcento(it.mWord).startsWith(inicio)
        }
        val outras = if (existe) emptyList() else sugestoes - setOfNotNull(troca)
        val antes = if (incompleta) 2 else 0
        return listOfNotNull(troca).map(::sugestao) + completam.take(antes) + outras.map(::sugestao) + completam.drop(antes)
    }

    // DICTIONARY_HARDCODED: sem a lixeira do toque longo, que só tira palavra do dicionário do teclado
    private fun sugestao(palavra: String) = SuggestedWordInfo(palavra, "", SuggestedWordInfo.MAX_SCORE,
        SuggestedWordInfo.KIND_CORRECTION, Dictionary.DICTIONARY_HARDCODED, SuggestedWordInfo.NOT_AN_INDEX, SuggestedWordInfo.NOT_A_CONFIDENCE)

    private fun semAcento(texto: String) =
        Normalizer.normalize(texto.lowercase(), Normalizer.Form.NFD).filterNot { Character.getType(it) == Character.NON_SPACING_MARK.toInt() }
}

object Corretor {
    /** O motor só sabe português do Brasil. Nos outros idiomas o teclado corrige como o HeliBoard. */
    @JvmStatic
    fun vale(idioma: Locale?) = Motor.pronto && idioma?.language == "pt" && idioma.country == "BR"

    /** A palavra que termina [antes], com o que está colado nela: em "www.exmplo" e "#exmplo" ele não mexe. */
    @JvmStatic
    fun avalia(antes: String) = avalia(antes, Settings.getValues().mBlockPotentiallyOffensive)

    private fun avalia(antes: String, semOfensivas: Boolean): Avaliacao? {
        val json = Motor.avalia(antes, semOfensivas)
        if (json.isEmpty()) return null
        val r = JSONObject(json)
        val sugestoes = r.getJSONArray("sugestoes")
        return Avaliacao(r.getString("palavra"), r.getString("depois"), r.getBoolean("existe"),
            if (r.isNull("troca")) null else r.getString("troca"), List(sugestoes.length(), sugestoes::getString), r.getBoolean("incompleta"))
    }

    /** Para o verificador ortográfico, que não diz onde a palavra está: com maiúscula, pode ser nome. */
    @JvmStatic
    fun existe(palavra: String) = avalia("a $palavra", false)?.existe == true

    /** A palavra sem a pontuação que veio colada. */
    @JvmStatic
    fun nucleo(palavra: String) = palavra.trim { !it.isLetterOrDigit() }
}
