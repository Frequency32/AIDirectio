package aiditer.aid

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.UserNotAuthenticatedException
import android.util.Base64
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.ProviderException
import java.security.SecureRandom
import java.security.UnrecoverableKeyException
import javax.crypto.BadPaddingException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Encrypts what this phone keeps itself: the chats with its own models. The key for them lies here, encrypted with another
 * one that never leaves the phone's key store and works only shortly after an unlock. So while AIDIter is locked, nobody
 * can read them, not even AIDIter.
 */
class Vault(context: Context) {
    private val kept = context.getSharedPreferences("vault", Context.MODE_PRIVATE)
    private val store = KeyStore.getInstance(STORE).apply { load(null) }
    private var key: SecretKey? = null

    /** Whether it opens without asking who is there, because the user wants it that way. */
    val open get() = kept.getBoolean("open", false)
    private val slot get() = kept.getString("slot", "").orEmpty()

    /**
     * Once the user has shown who they are. Gives false if what was in it can't be opened any more: Android destroys the
     * outer key when the phone's screen lock is removed. Then it begins anew.
     */
    @Synchronized
    fun unlock(open: Boolean): Boolean {
        if (key != null) return true
        val wrapped = kept.getString("key", null)
        if (wrapped != null) for (left in 2 downTo 0) try {
            // No key at all: Android has destroyed it.
            val outer = store.getKey(NAME + slot, null) as? SecretKey ?: break
            key = SecretKeySpec(decrypt(outer, Base64.decode(wrapped, Base64.NO_WRAP), NAME), "AES")
            return true
        } catch (_: UserNotAuthenticatedException) {
            throw Problem("locked")
        } catch (_: KeyPermanentlyInvalidatedException) {
            break
        } catch (problem: Exception) {
            if (problem !is GeneralSecurityException && problem !is ProviderException) throw problem
            // The key store may only be busy for a moment. A new key would make all chats unreadable for good, so that
            // happens only after three times one of the two answers that can mean "gone".
            if (left > 0) Thread.sleep(300)
            else if (problem !is UnrecoverableKeyException && problem !is BadPaddingException) throw Problem("locked")
        }
        keep(SecretKeySpec(ByteArray(32).also(SecureRandom()::nextBytes), "AES"), open)
        return wrapped == null
    }

    @Synchronized
    fun lock() {
        key = null
    }

    /** Android can't change later whether a key needs an unlock, so the outer one is replaced. */
    @Synchronized
    fun change(open: Boolean) {
        if (open != this.open) keep(key ?: throw Problem("locked"), open)
    }

    private fun keep(inner: SecretKey, open: Boolean) {
        val old = slot
        val new = if (old.isEmpty()) "2" else ""
        try {
            val about = KeyGenParameterSpec.Builder(NAME + new, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT).setKeySize(256)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .apply { if (!open) setUserAuthenticationRequired(true).setUserAuthenticationParameters(UNLOCKED, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL) }.build()
            val outer = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(about) }.generateKey()
            val wrapped = Base64.encodeToString(encrypt(outer, inner.encoded, NAME), Base64.NO_WRAP)
            check(kept.edit().putString("key", wrapped).putString("slot", new).putBoolean("open", open).commit())
        } catch (_: UserNotAuthenticatedException) {
            runCatching { store.deleteEntry(NAME + new) }
            throw Problem("locked")
        }
        key = inner
        runCatching { store.deleteEntry(NAME + old) }
    }

    /** `name` is bound to it, so that one thing can't be passed off as another. */
    fun seal(data: ByteArray, name: String): ByteArray = encrypt(key ?: throw Problem("locked"), data, name)
    fun unseal(data: ByteArray, name: String): ByteArray = decrypt(key ?: throw Problem("locked"), data, name)

    private fun encrypt(key: SecretKey, data: ByteArray, name: String): ByteArray = Cipher.getInstance(CIPHER).run {
        init(Cipher.ENCRYPT_MODE, key)
        updateAAD(name.toByteArray())
        iv + doFinal(data)
    }

    private fun decrypt(key: SecretKey, all: ByteArray, name: String): ByteArray = Cipher.getInstance(CIPHER).run {
        init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, all, 0, 12))
        updateAAD(name.toByteArray())
        doFinal(all, 12, all.size - 12)
    }

    private companion object {
        const val STORE = "AndroidKeyStore"
        const val NAME = "vault"
        const val CIPHER = "AES/GCM/NoPadding"
        /** Seconds after an unlock. */
        const val UNLOCKED = 120
    }
}
