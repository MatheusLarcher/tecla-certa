// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import androidx.test.core.app.ApplicationProvider
import helium314.keyboard.latin.App
import helium314.keyboard.latin.utils.ToolbarKey
import helium314.keyboard.latin.utils.defaultPinnedToolbarPref
import helium314.keyboard.settings.SettingsContainer
import helium314.keyboard.settings.SettingsWithoutKey
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

@RunWith(RobolectricTestRunner::class)
class IconesTest {
    @Test fun `toda opcao tem icone`() {
        val comIconeProprio = setOf(CREDITOS, POLITICA, "tecla_certa_heliboard", SettingsWithoutKey.APP, SettingsWithoutKey.VERSION, SettingsWithoutKey.LICENSE,
            SettingsWithoutKey.HIDDEN_FEATURES, SettingsWithoutKey.GITHUB, SettingsWithoutKey.GITHUB_WIKI, SettingsWithoutKey.COMMUNITY_LINKS, SettingsWithoutKey.SAVE_LOG)
        val todas = SettingsContainer(ApplicationProvider.getApplicationContext<App>()).filter("").map { it.key }
        assertTrue(todas.size > 100)
        assertEquals(emptyList(), todas.filter { it !in iconesDasOpcoes && it !in comIconeProprio && !it.startsWith("layout_") })
    }

    @Test fun `o liga e desliga do corretor fica fixo na barra`() =
        assertTrue("${ToolbarKey.AUTOCORRECT.name}:true" in defaultPinnedToolbarPref)
}
