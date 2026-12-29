package dev.tether.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileNotFoundException
import java.security.KeyStore
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

data class Pairing(
    val id: String,
    val code: String,
    val privateKey: ByteArray,
    val publicKey: ByteArray,
)

class PairingStore(context: Context) {
    private val file = AtomicFile(File(context.filesDir, "pairings"))

    @Synchronized
    fun load(): Result<List<Pairing>> = runCatching {
        val sealed = try {
            file.readFully()
        } catch (missing: FileNotFoundException) {
            if (!file.baseFile.exists()) return Result.success(emptyList())
            throw missing
        }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed, 0, IV))
        val list = JSONArray(String(cipher.doFinal(sealed, IV, sealed.size - IV)))
        (0 until list.length()).map { index ->
            val item = list.getJSONObject(index)
            Pairing(
                item.getString("id"),
                item.getString("code"),
                decode(item.getString("private")),
                decode(item.getString("public")),
            )
        }
    }

    @Synchronized
    fun add(code: String, privateKey: ByteArray, publicKey: ByteArray): Pairing {
        val current = load().getOrThrow()
        val pairing = Pairing(UUID.randomUUID().toString(), code, privateKey, publicKey)
        save(current.filter { it.code != code } + pairing)
        return pairing
    }

    @Synchronized
    fun remove(id: String) = save(load().getOrThrow().filter { it.id != id })

    private fun save(pairings: List<Pairing>) {
        val list = JSONArray()
        for (pairing in pairings) {
            list.put(
                JSONObject()
                    .put("id", pairing.id)
                    .put("code", pairing.code)
                    .put("private", encode(pairing.privateKey))
                    .put("public", encode(pairing.publicKey)),
            )
        }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val sealed = cipher.iv + cipher.doFinal(list.toString().toByteArray())
        val output = file.startWrite()
        try {
            output.write(sealed)
            file.finishWrite(output)
        } catch (error: Exception) {
            file.failWrite(output)
            throw error
        }
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(PROVIDER).apply { load(null) }
        (store.getKey(ALIAS, null) as SecretKey?)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER)
        generator.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private fun encode(bytes: ByteArray) = Base64.encodeToString(bytes, Base64.NO_WRAP)

    private fun decode(text: String) = Base64.decode(text, Base64.NO_WRAP)

    private companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val ALIAS = "tether-pairings"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV = 12
    }
}
