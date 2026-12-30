// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import android.content.Context
import androidx.annotation.StringRes
import helium314.keyboard.latin.R
import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.net.SocketTimeoutException
import java.net.URL
import javax.net.ssl.HttpsURLConnection

/** O que impediu a IA. As mesmas do PC (`ia/src/lib.rs`), com o que cabe na barra e o que fazer. */
enum class Falha(@StringRes val resumo: Int, @StringRes val explica: Int, val soOutraChave: Boolean = false) {
    SEM_CHAVE(R.string.tc_falha_sem_chave, R.string.tc_falha_sem_chave_explica, true),
    CHAVE(R.string.tc_falha_chave, R.string.tc_falha_chave_explica, true),
    SEM_WORKSPACE(R.string.tc_falha_workspace, R.string.tc_falha_workspace_explica, true),
    SEM_CREDITO(R.string.tc_falha_credito, R.string.tc_falha_credito_explica),
    LIMITE(R.string.tc_falha_limite, R.string.tc_falha_limite_explica),
    DEMORA(R.string.tc_falha_demora, R.string.tc_falha_demora_explica),
    SEM_REDE(R.string.tc_falha_rede, R.string.tc_falha_rede_explica),
    RECUSA(R.string.tc_falha_recusa, R.string.tc_falha_recusa_explica),
    SERVICO(R.string.tc_falha_servico, R.string.tc_falha_servico_explica),
}

class FalhaDaIa(val falha: Falha) : Exception()

/** [inicio]: letras do começo da frase que não foram enviadas. [texto] ainda precisa passar por [Motor.filtra]. */
class Resposta(val inicio: Int, val texto: String)

/** A conversa com a Anthropic, direto do aparelho e com a chave da pessoa. Nada daqui vai para arquivo ou log, nem a exceção: ela traz o texto. */
object Chamada {
    private const val ENDERECO = "https://api.anthropic.com/v1/messages"
    /** Depois disso a frase já andou e a resposta não serve mais. */
    private const val ESPERA = 4000

    /** O que impediu o último pedido. O teclado e as configurações olham o mesmo lugar. */
    @Volatile var falha: Falha? = null

    /** Fora da linha principal. Esconde os dados pessoais e envia as últimas palavras da frase. */
    fun corrige(contexto: Context, frase: String): Resposta = try {
        val chave = Chave.le(contexto) ?: throw FalhaDaIa(Falha.SEM_CHAVE)
        val pedido = JSONObject(Motor.pedido(frase))
        val texto = envia(chave, pedido.getString("corpo"))
        falha = null
        Resposta(pedido.getInt("inicio"), texto)
    } catch (e: FalhaDaIa) {
        falha = e.falha
        throw e
    }

    private fun envia(chave: String, corpo: String): String {
        val conexao = URL(ENDERECO).openConnection() as HttpsURLConnection
        try {
            conexao.connectTimeout = ESPERA
            conexao.readTimeout = ESPERA
            conexao.instanceFollowRedirects = false // a chave só vai para este endereço
            conexao.doOutput = true
            conexao.setRequestProperty("content-type", "application/json")
            conexao.setRequestProperty("x-api-key", chave)
            conexao.setRequestProperty("anthropic-version", "2026-10-21")
            conexao.setRequestProperty("user-agent", "tecla-certa") // o padrão do Android diz o modelo do aparelho
            conexao.outputStream.use { it.write(corpo.encodeToByteArray()) }
            when (conexao.responseCode) {
                200 -> Unit
                400 -> throw FalhaDaIa(Falha.SEM_WORKSPACE)
                401, 403 -> throw FalhaDaIa(Falha.CHAVE)
                402 -> throw FalhaDaIa(Falha.SEM_CREDITO)
                429 -> throw FalhaDaIa(Falha.LIMITE)
                else -> throw FalhaDaIa(Falha.SERVICO)
            }
            val resposta = JSONObject(conexao.inputStream.use { it.readBytes() }.decodeToString())
            if (resposta.optString("stop_reason") != "end_turn") throw FalhaDaIa(Falha.RECUSA)
            val partes = resposta.getJSONArray("content")
            return (0 until partes.length()).joinToString("") { partes.getJSONObject(it).optString("text") }
        } catch (_: SocketTimeoutException) {
            throw FalhaDaIa(Falha.DEMORA)
        } catch (_: IOException) {
            throw FalhaDaIa(Falha.SEM_REDE)
        } catch (_: IllegalArgumentException) {
            throw FalhaDaIa(Falha.CHAVE) // a chave tem letra que não cabe num cabeçalho
        } catch (_: JSONException) {
            throw FalhaDaIa(Falha.SERVICO)
        }
    }
}
