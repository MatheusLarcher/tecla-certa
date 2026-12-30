// SPDX-License-Identifier: GPL-3.0-only
package com.larchertech.teclacerta

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import androidx.annotation.RequiresApi
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** A chave da Anthropic, cifrada por uma chave que não sai do cofre do aparelho e fora de toda cópia de segurança. */
object Chave {
    private const val APELIDO = "tecla-certa-ia"
    private const val COFRE = "AndroidKeyStore"
    private const val CIFRA = "AES/GCM/NoPadding"
    private const val IV = 12

    /** O cofre do Android 5 não cifra assim. */
    val cabe = Build.VERSION.SDK_INT >= Build.VERSION_CODES.M

    private fun arquivo(contexto: Context) = File(contexto.noBackupFilesDir, "ia.cifrada")

    fun existe(contexto: Context) = arquivo(contexto).exists()

    /** Nulo também se o aparelho trocou de cofre: a chave precisa ser gravada de novo. */
    fun le(contexto: Context): String? {
        if (!cabe || !existe(contexto)) return null
        return tenta {
            val dados = arquivo(contexto).readBytes()
            cifra(Cipher.DECRYPT_MODE, dados.copyOf(IV)).doFinal(dados, IV, dados.size - IV).decodeToString()
        }
    }

    /** Se gravou. */
    fun grava(contexto: Context, chave: String): Boolean {
        if (!cabe) return false
        return tenta {
            val cifra = cifra(Cipher.ENCRYPT_MODE, null)
            arquivo(contexto).writeBytes(cifra.iv + cifra.doFinal(chave.trim().encodeToByteArray()))
        } != null
    }

    /** Se apagou. */
    fun apaga(contexto: Context): Boolean {
        val foi = arquivo(contexto).delete()
        runCatching { KeyStore.getInstance(COFRE).apply { load(null) }.deleteEntry(APELIDO) }
        return foi
    }

    private fun <T> tenta(faz: () -> T): T? = try {
        faz()
    } catch (_: GeneralSecurityException) {
        null
    } catch (_: IOException) {
        null
    } catch (_: RuntimeException) {
        null // o cofre de alguns aparelhos falha assim, e um arquivo cortado também
    }

    @RequiresApi(Build.VERSION_CODES.M)
    private fun cifra(modo: Int, iv: ByteArray?): Cipher {
        val cofre = KeyStore.getInstance(COFRE).apply { load(null) }
        val segredo = cofre.getKey(APELIDO, null) as SecretKey? ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, COFRE).run {
            init(KeyGenParameterSpec.Builder(APELIDO, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build())
            generateKey()
        }
        return Cipher.getInstance(CIFRA).apply { init(modo, segredo, iv?.let { GCMParameterSpec(128, it) }) }
    }
}
