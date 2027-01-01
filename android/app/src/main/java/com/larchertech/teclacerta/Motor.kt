// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import android.content.Context
import androidx.core.content.edit
import helium314.keyboard.latin.utils.Log
import helium314.keyboard.latin.utils.prefs
import java.io.File

/** O motor de correção em Rust (pasta `motor/`), o mesmo do Windows e do Linux. Roda no aparelho e não usa a rede. */
object Motor {
    /** Até o dicionário abrir, e onde a biblioteca não existe (testes no PC), o teclado corrige como o HeliBoard. */
    @JvmStatic @Volatile
    var pronto = false
        private set

    /** Fora da linha principal: lê o dicionário inteiro. */
    fun prepara(contexto: Context) {
        try {
            System.loadLibrary("tecla_certa")
        } catch (_: UnsatisfiedLinkError) {
            Log.e("Motor", "o pacote não traz o motor para este aparelho")
            return
        }
        fun dados(nome: String) = contexto.assets.open(nome).use { it.readBytes() }
        abre(dados("palavras.fst"), dados("pares.fst"), File(contexto.filesDir, ENSINADAS).path)
        val prefs = contexto.prefs()
        if (!prefs.getBoolean(Ajustes.SEM_ACENTO_ESQUECIDAS, false) && esqueceSemAcento())
            prefs.edit { putBoolean(Ajustes.SEM_ACENTO_ESQUECIDAS, true) }
        pronto = true
    }

    /** Dentro da pasta do app, para a cópia de segurança em arquivo levar também. */
    const val ENSINADAS = "tecla_certa/palavras.txt"

    @JvmStatic private external fun abre(dicionario: ByteArray, pares: ByteArray, ensinadas: String)
    @JvmStatic external fun avalia(antes: String, semOfensivas: Boolean): String
    @JvmStatic external fun ensina(palavra: String): Boolean
    /** A pessoa apagou logo depois da troca. Se isso ensinou a palavra. */
    @JvmStatic external fun desfeita(digitada: String, trocada: String): Boolean
    @JvmStatic private external fun esqueceSemAcento(): Boolean
    /** A pessoa apagou [apagada] e fechou a palavra que termina [texto]. Se isso ensinou a troca. */
    @JvmStatic external fun aprende(apagada: String, texto: String): Boolean
    /** A IA trocou [velho] por [novo], entre [antes] e [depois]. O que aprendeu a trocar; vazio: nada. */
    @JvmStatic external fun aprendeDaIa(antes: String, velho: String, novo: String, depois: String): String
    /** A pessoa apagou o que um conserto pôs no lugar do fim de [texto]. Na segunda vez ele sai; [deVez], já na primeira. */
    @JvmStatic external fun recusa(texto: String, deVez: Boolean): Int
    const val NAO_ERA_CONSERTO = 0
    const val SAIU = 2
    @JvmStatic external fun esqueceConserto(errada: String): Boolean
    @JvmStatic external fun consertos(): String
    @JvmStatic external fun esquece(palavra: String): Boolean
    @JvmStatic external fun ensinadas(): String
    @JvmStatic external fun recarrega()
    @JvmStatic external fun pedido(frase: String): String
    @JvmStatic external fun filtra(frase: String, resposta: String, desfeitas: String): String
}
