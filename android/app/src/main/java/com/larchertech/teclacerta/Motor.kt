// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import android.content.Context
import helium314.keyboard.latin.utils.Log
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
        pronto = true
    }

    /** Dentro da pasta do app, para a cópia de segurança em arquivo levar também. */
    const val ENSINADAS = "tecla_certa/palavras.txt"

    @JvmStatic private external fun abre(dicionario: ByteArray, pares: ByteArray, ensinadas: String)
    @JvmStatic external fun avalia(antes: String, semOfensivas: Boolean): String
    @JvmStatic external fun ensina(palavra: String): Boolean
    @JvmStatic external fun esquece(palavra: String): Boolean
    @JvmStatic external fun ensinadas(): String
    @JvmStatic external fun recarrega()
    @JvmStatic external fun pedido(frase: String): String
    @JvmStatic external fun filtra(frase: String, resposta: String, desfeitas: String): String
}
