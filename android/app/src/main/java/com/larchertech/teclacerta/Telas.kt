// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import android.content.Context
import android.graphics.drawable.Drawable
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import androidx.core.graphics.drawable.toBitmap
import helium314.keyboard.latin.AppsManager
import helium314.keyboard.latin.R
import helium314.keyboard.latin.common.Links
import helium314.keyboard.latin.utils.DeleteButton
import helium314.keyboard.latin.utils.dpToPx
import helium314.keyboard.latin.utils.prefs
import helium314.keyboard.settings.SearchSettingsScreen
import helium314.keyboard.settings.Setting
import helium314.keyboard.settings.dialogs.ThreeButtonAlertDialog
import helium314.keyboard.settings.preferences.ListPreference
import helium314.keyboard.settings.preferences.Preference
import helium314.keyboard.settings.preferences.SwitchPreference
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray

const val PALAVRAS_ENSINADAS = "tecla_certa_palavras"
const val CHAVE_DA_IA = "tecla_certa_ia_chave"
const val COMO_CRIAR = "tecla_certa_ia_como_criar"
const val CREDITOS = "tecla_certa_creditos"
const val POLITICA = "tecla_certa_politica"
private const val PASSO_A_PASSO = "https://platform.claude.com/docs/en/get-api-key"

@Composable
fun IaScreen(onClickBack: () -> Unit) {
    SearchSettingsScreen(onClickBack, stringResource(R.string.tc_ia), listOf(Ajustes.IA, Ajustes.IA_MODO, CHAVE_DA_IA, COMO_CRIAR))
}

fun createIaSettings(context: Context) = listOf(
    Setting(context, Ajustes.IA, R.string.tc_ia_ligar, if (Chave.cabe) R.string.tc_ia_ligar_ajuda else R.string.tc_ia_android_antigo) { setting ->
        var avisando by rememberSaveable { mutableStateOf(false) }
        SwitchPreference(setting, false, allowCheckedChange = { liga ->
            avisando = liga && Chave.cabe // só liga depois do aceite
            !liga
        })
        if (avisando) AvisoDaIa { avisando = false }
    },
    Setting(context, Ajustes.IA_MODO, R.string.tc_ia_modo) { setting ->
        ListPreference(setting, listOf(
            stringResource(R.string.tc_ia_modo_sozinha) to Ajustes.SOZINHA,
            stringResource(R.string.tc_ia_modo_sugere) to Ajustes.SUGERE,
            stringResource(R.string.tc_ia_modo_botao) to Ajustes.BOTAO,
        ), Ajustes.SOZINHA)
    },
    Setting(context, CHAVE_DA_IA, R.string.tc_chave) { setting ->
        val contexto = LocalContext.current
        var aberto by rememberSaveable { mutableStateOf(false) }
        var vez by remember { mutableStateOf(0) } // a chave ou a falha pode ter mudado
        val (gravada, falha) = remember(vez, aberto) { Chave.existe(contexto) to Chamada.falha }
        Preference(
            name = setting.title,
            description = stringResource(if (!gravada) R.string.tc_chave_falta else falha?.explica ?: R.string.tc_chave_gravada),
            onClick = { aberto = true }
        )
        if (aberto) DialogoDaChave(gravada, { vez++ }) { aberto = false }
    },
    Setting(context, COMO_CRIAR, R.string.tc_como_criar) { setting ->
        val navegador = LocalUriHandler.current
        var aberto by rememberSaveable { mutableStateOf(false) }
        Preference(name = setting.title, onClick = { aberto = true })
        if (aberto) ThreeButtonAlertDialog(
            onDismissRequest = { aberto = false },
            onConfirmed = { runCatching { navegador.openUri(PASSO_A_PASSO) } },
            confirmButtonText = stringResource(R.string.tc_passo_a_passo),
            cancelButtonText = stringResource(R.string.dialog_close),
            scrollContent = true,
            title = { Text(setting.title) },
            content = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(R.string.tc_como_criar_1, R.string.tc_como_criar_2, R.string.tc_como_criar_3).forEach { Ajuda(it) }
                }
            }
        )
    },
)

fun createCorretorSettings(context: Context) = listOf(
    Setting(context, PALAVRAS_ENSINADAS, R.string.tc_palavras) { setting ->
        var aberto by rememberSaveable { mutableStateOf(false) }
        var palavras by remember { mutableStateOf(ensinadas()) }
        Preference(
            name = setting.title,
            description = if (palavras.isEmpty()) stringResource(R.string.tc_palavras_nenhuma)
                else pluralStringResource(R.plurals.tc_palavras_quantas, palavras.size, palavras.size),
            onClick = { palavras = ensinadas(); aberto = true }
        )
        if (aberto) ThreeButtonAlertDialog(
            onDismissRequest = { aberto = false },
            onConfirmed = { },
            confirmButtonText = null,
            cancelButtonText = stringResource(R.string.dialog_close),
            title = { Text(setting.title) },
            content = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Ajuda(R.string.tc_palavras_ajuda)
                    LazyColumn {
                        items(palavras, { it.toString() }) { palavra ->
                            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                                Text(palavra.toString(), Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                                DeleteButton {
                                    if (palavra.certa == null) Motor.esquece(palavra.errada) else Motor.esqueceConserto(palavra.errada, palavra.certa)
                                    palavras = ensinadas()
                                }
                            }
                        }
                    }
                }
            }
        )
    },
    Setting(context, Ajustes.PARADOS, R.string.tc_parados) { setting ->
        val prefs = LocalContext.current.prefs()
        var aberto by rememberSaveable { mutableStateOf(false) }
        var parados by remember { mutableStateOf(Ajustes.parados(prefs)) }
        Preference(
            name = setting.title,
            description = if (parados.isEmpty()) stringResource(R.string.tc_parados_nenhum)
                else pluralStringResource(R.plurals.tc_parados_quantos, parados.size, parados.size),
            onClick = { aberto = true }
        )
        if (aberto) DialogoDosApps(parados, {
            parados = it
            prefs.edit { putStringSet(Ajustes.PARADOS, it) }
        }) { aberto = false }
    },
)

/** A Play Store pede este endereço também dentro do app. */
fun createPolitica(context: Context) = Setting(context, POLITICA, R.string.tc_politica, R.string.tc_politica_ajuda) { setting ->
    val navegador = LocalUriHandler.current
    Preference(
        name = setting.title,
        description = setting.description,
        onClick = { runCatching { navegador.openUri(Links.PRIVACIDADE) } },
        icon = R.drawable.ic_settings_about_license
    )
}

/** Os dicionários e as bibliotecas pedem que o crédito e a licença vão junto do programa. */
fun createCreditos(context: Context) = Setting(context, CREDITOS, R.string.tc_creditos, R.string.tc_creditos_ajuda) { setting ->
    var aberto by rememberSaveable { mutableStateOf(false) }
    Preference(name = setting.title, description = setting.description, onClick = { aberto = true }, icon = R.drawable.ic_settings_about_license)
    if (aberto) {
        val arquivos = LocalContext.current.assets
        val paragrafos = remember {
            listOf("creditos.txt", "licencas.txt").flatMap { nome -> arquivos.open(nome).reader().use { it.readText() }.trim().split("\n\n") }
        }
        ThreeButtonAlertDialog(
            onDismissRequest = { aberto = false },
            onConfirmed = { },
            confirmButtonText = null,
            cancelButtonText = stringResource(R.string.dialog_close),
            title = { Text(setting.title) },
            content = {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(paragrafos) { Text(it, style = MaterialTheme.typography.bodyMedium) }
                }
            }
        )
    }
}

/** Uma palavra que o corretor deixa em paz ou, com [certa], um conserto que ele repete. */
private class Ensinada(val errada: String, val certa: String?) {
    override fun toString() = if (certa == null) errada else "$errada → $certa"
}

private fun ensinadas(): List<Ensinada> {
    if (!Motor.pronto) return emptyList()
    val palavras = JSONArray(Motor.ensinadas())
    val consertos = JSONArray(Motor.consertos())
    return List(palavras.length()) { Ensinada(palavras.getString(it), null) } +
        List(consertos.length()) { consertos.getJSONArray(it).let { par -> Ensinada(par.getString(0), par.getString(1)) } }
}

@Composable
private fun Ajuda(@StringRes texto: Int) =
    Text(stringResource(texto), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)

/** O que passa a sair do aparelho. A IA só liga por este botão. */
@Composable
private fun AvisoDaIa(fecha: () -> Unit) {
    val navegador = LocalUriHandler.current
    val prefs = LocalContext.current.prefs()
    ThreeButtonAlertDialog(
        onDismissRequest = fecha,
        onConfirmed = {
            Chamada.falha = null
            prefs.edit { putBoolean(Ajustes.IA, true) }
        },
        confirmButtonText = stringResource(R.string.tc_aviso_aceita),
        cancelButtonText = stringResource(R.string.tc_aviso_recusa),
        scrollContent = true,
        title = { Text(stringResource(R.string.tc_aviso)) },
        content = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                listOf(
                    R.string.tc_aviso_o_que to R.string.tc_aviso_o_que_texto,
                    R.string.tc_aviso_para_onde to R.string.tc_aviso_para_onde_texto,
                    R.string.tc_aviso_quando to R.string.tc_aviso_quando_texto,
                    R.string.tc_aviso_escondido to R.string.tc_aviso_escondido_texto,
                    R.string.tc_aviso_guarda to R.string.tc_aviso_guarda_texto,
                    R.string.tc_aviso_desligar to R.string.tc_aviso_desligar_texto,
                ).forEach { (nome, texto) ->
                    Column {
                        Text(stringResource(nome), fontWeight = FontWeight.Bold)
                        Text(stringResource(texto))
                    }
                }
                TextButton({ runCatching { navegador.openUri(Links.PRIVACIDADE) } }) { Text(stringResource(R.string.tc_politica)) }
            }
        }
    )
}

@Composable
private fun DialogoDaChave(gravada: Boolean, mudou: () -> Unit, fecha: () -> Unit) {
    val contexto = LocalContext.current
    val escopo = rememberCoroutineScope()
    var chave by remember { mutableStateOf("") } // some se o diálogo fechar: não vai para o estado salvo da tela
    var recado by remember { mutableStateOf<Int?>(null) }
    var trabalhando by remember { mutableStateOf(false) }
    var apagando by remember { mutableStateOf(false) }

    fun testa() {
        trabalhando = true
        recado = R.string.tc_chave_testando
        escopo.launch {
            recado = withContext(Dispatchers.IO) {
                try {
                    Chamada.corrige(contexto, "eu quero sabe mais não deu")
                    R.string.tc_chave_funciona
                } catch (e: FalhaDaIa) {
                    e.falha.explica
                }
            }
            trabalhando = false
            mudou()
        }
    }

    fun grava() {
        val nova = chave.trim()
        if (nova.isEmpty() || nova.any { it !in '!'..'~' }) {
            recado = R.string.tc_chave_estranha
        } else if (!Chave.grava(contexto, nova)) {
            recado = R.string.tc_chave_nao_gravou
        } else {
            chave = ""
            mudou()
            testa()
        }
    }

    ThreeButtonAlertDialog(
        onDismissRequest = fecha,
        onConfirmed = { },
        confirmButtonText = null,
        cancelButtonText = stringResource(R.string.dialog_close),
        scrollContent = true,
        title = { Text(stringResource(R.string.tc_chave)) },
        content = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                TextField(
                    value = chave,
                    onValueChange = { chave = it },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !trabalhando,
                    singleLine = true,
                    label = { Text(stringResource(if (gravada) R.string.tc_chave_cole_outra else R.string.tc_chave_cole)) },
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password),
                )
                Button(::grava, enabled = chave.isNotBlank() && !trabalhando) { Text(stringResource(R.string.tc_chave_grava)) }
                recado?.let { Text(stringResource(it), Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
                if (gravada) {
                    Ajuda(R.string.tc_chave_gravada_onde)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(::testa, enabled = !trabalhando) { Text(stringResource(R.string.tc_chave_testa)) }
                        TextButton({
                            if (apagando) {
                                recado = if (Chave.apaga(contexto)) R.string.tc_chave_apagada else R.string.tc_chave_nao_apagou
                                Chamada.falha = null
                                mudou()
                            }
                            apagando = !apagando
                        }, enabled = !trabalhando) {
                            Text(stringResource(if (apagando) R.string.tc_chave_apaga_mesmo else R.string.tc_chave_apaga), color = MaterialTheme.colorScheme.error)
                        }
                    }
                }
            }
        }
    )
}

@Composable
private fun DialogoDosApps(parados: Set<String>, muda: (Set<String>) -> Unit, fecha: () -> Unit) {
    val contexto = LocalContext.current
    var busca by rememberSaveable { mutableStateOf("") }
    var apps by remember { mutableStateOf(emptyList<Triple<String, String, Drawable?>>()) }
    LaunchedEffect(Unit) {
        apps = withContext(Dispatchers.IO) { AppsManager(contexto).getPackagesWithNameAndIcon() }
            .sortedWith(compareBy({ it.first !in parados }, { it.second.lowercase() }))
    }
    ThreeButtonAlertDialog(
        onDismissRequest = fecha,
        onConfirmed = { },
        confirmButtonText = null,
        cancelButtonText = stringResource(R.string.dialog_close),
        title = { Text(stringResource(R.string.tc_parados)) },
        content = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Ajuda(R.string.tc_parados_ajuda)
                TextField(busca, { busca = it }, Modifier.fillMaxWidth(), singleLine = true, label = { Text(stringResource(R.string.label_search_key)) })
                LazyColumn {
                    items(apps.filter { it.second.contains(busca, true) }, { it.first }) { (pacote, nome, icone) ->
                        val parado = pacote in parados
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(parado, role = Role.Checkbox) {
                                muda(if (it) parados + pacote else parados - pacote)
                            },
                            Arrangement.spacedBy(12.dp),
                            Alignment.CenterVertically
                        ) {
                            Box(Modifier.size(32.dp)) {
                                val lado = 32.dpToPx(LocalResources.current)
                                icone?.let { Image(it.toBitmap(lado, lado).asImageBitmap(), null) }
                            }
                            Text(nome, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                            Checkbox(parado, null)
                        }
                    }
                }
            }
        }
    )
}
