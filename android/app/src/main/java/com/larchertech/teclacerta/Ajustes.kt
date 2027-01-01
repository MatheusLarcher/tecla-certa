// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import android.content.SharedPreferences

/** As preferências que o Tecla Certa acrescenta às do teclado. A chave da IA não fica aqui, porque a cópia em arquivo exporta todas: ver [Chave]. */
object Ajustes {
    const val IA = "tecla_certa_ia"
    const val IA_MODO = "tecla_certa_ia_modo"
    const val PARADOS = "tecla_certa_apps_parados"
    /** As "nao" e "voce" que um apagar ensinava até a 0.1.4 já saíram da lista. */
    const val SEM_ACENTO_ESQUECIDAS = "tecla_certa_sem_acento_esquecidas"

    const val SOZINHA = "sozinha"
    const val SUGERE = "sugere"
    const val BOTAO = "botao"

    fun ia(prefs: SharedPreferences) = prefs.getBoolean(IA, false)
    fun modo(prefs: SharedPreferences) = prefs.getString(IA_MODO, SOZINHA)!!
    fun parados(prefs: SharedPreferences): Set<String> = prefs.getStringSet(PARADOS, emptySet())!!

    /** O corretor e a IA não trabalham neste app. */
    @JvmStatic
    fun parado(prefs: SharedPreferences, app: String?) = app in parados(prefs)
}
