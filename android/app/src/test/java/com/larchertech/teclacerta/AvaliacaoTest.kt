// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import com.android.inputmethod.keyboard.ProximityInfo
import helium314.keyboard.latin.NgramContext
import helium314.keyboard.latin.SuggestedWords.SuggestedWordInfo
import helium314.keyboard.latin.common.ComposedData
import helium314.keyboard.latin.dictionary.Dictionary
import helium314.keyboard.latin.settings.SettingsValuesForSuggestion
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.Locale
import kotlin.test.Test
import kotlin.test.assertEquals

@RunWith(RobolectricTestRunner::class)
class AvaliacaoTest {
    private fun junta(palavra: String, existe: Boolean, troca: String?, doMotor: List<String>, incompleta: Boolean, vararg doTeclado: String) =
        Avaliacao(palavra, "", existe, troca, doMotor, incompleta).junta(doTeclado.map {
            SuggestedWordInfo(it, "", 1, SuggestedWordInfo.KIND_COMPLETION, principal, 0, 0)
        }).map { it.mWord }

    @Test fun `a troca vem primeiro e o teclado so completa`() =
        assertEquals(listOf("máquina", "marina", "máquinas"),
            junta("maquina", false, "máquina", listOf("máquina", "marina"), false, "máquinas", "aqui"))

    @Test fun `palavra pela metade mostra antes como ela termina`() =
        assertEquals(listOf("máquina", "máquinas", "aqui", "maquiagem"),
            junta("maqui", false, null, listOf("aqui"), true, "máquina", "máquinas", "maquiagem"))

    @Test fun `palavra certa nao ganha correcao`() =
        assertEquals(listOf("casaco"), junta("casa", true, null, listOf("caso"), false, "casaco"))

    @Test fun `numero no lugar da primeira letra fica fora da composicao`() {
        val avaliacao = Avaliacao("0ra", "", false, "pra", listOf("pra"), false)
        assertEquals(true to "ra", avaliacao.varias to avaliacao.ultima())
        assertEquals(false, Avaliacao("faz3r", "", false, "fazer", listOf("fazer"), false).varias)
    }

    @Test fun `o que se ensina vai sem a pontuacao`() = assertEquals("amanhã", Corretor.nucleo("(amanhã),"))

    private val principal = object : Dictionary(TYPE_MAIN, Locale("pt", "BR")) {
        override fun getSuggestions(composedData: ComposedData?, ngramContext: NgramContext?, proximityInfoHandle: Long,
            settingsValuesForSuggestion: SettingsValuesForSuggestion?, sessionId: Int, weightForLocale: Float,
            inOutWeightOfLangModelVsSpatialModel: FloatArray?): ArrayList<SuggestedWordInfo>? = null
        override fun isInDictionary(word: String?) = false
    }
}
