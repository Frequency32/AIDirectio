package aiditer.aid

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties.AUTH_BIOMETRIC_STRONG
import android.security.keystore.KeyProperties.AUTH_DEVICE_CREDENTIAL
import android.security.keystore.KeyProperties.DIGEST_SHA256
import android.security.keystore.KeyProperties.PURPOSE_SIGN
import android.security.keystore.KeyProtection
import android.security.keystore.StrongBoxUnavailableException
import android.security.keystore.UserNotAuthenticatedException
import android.util.Base64
import java.math.BigInteger
import java.nio.ByteBuffer
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import javax.crypto.Mac
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import link.Link
import org.json.JSONArray
import org.json.JSONObject

/** Something went wrong; `word` says what, in the gateway's words. */
class Problem(val word: String) : Exception(word)

class Model(val source: String, val name: String, val title: String)

/** A saved chat. `place` is where the searched words are. */
class Listed(val id: String, val name: String, val place: String)

class Message(val mine: Boolean, val text: String)

/** The computer at home. The other side of all this is crates/gateway/src/phones.rs. */
class Home(context: Context) : Side {
    private val kept = context.getSharedPreferences("home", Context.MODE_PRIVATE)
    private val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    val host get() = kept.getString("host", "") ?: ""
    private val id get() = kept.getString("id", "") ?: ""
    val paired get() = id.isNotEmpty()
    /** Which of the two places holds the pair of keys that is in use. The other one is only for replacing them. */
    private val slot get() = kept.getString("slot", "") ?: ""
    private val other get() = if (slot.isEmpty()) "2" else ""
    /** Whether the keys work without an unlock, because the user wants it that way. */
    val open get() = isOpen(slot)
    private fun isOpen(slot: String) = kept.getBoolean("open$slot", false)

    /** Forgets the computer and the keys for it. */
    fun forget() {
        Link.leave()
        kept.edit().clear().commit()
        for (slot in listOf("", "2")) delete(slot)
    }

    private fun delete(slot: String) {
        for (key in listOf(FIRST, SECOND)) runCatching { store.deleteEntry(key + slot) }
    }

    /** Android can't change later whether a key needs an unlock. So both are replaced, and the computer is told. */
    suspend fun changeKeys(open: Boolean) = withContext(Dispatchers.IO) {
        // Also finds out which pair is good, if an earlier change broke off.
        signIn()
        val old = slot
        val new = other
        delete(new)
        val key = to64(newKey(new, open))
        val second = store.getKey(SECOND + old, null) as? SecretKey ?: throw Problem("not-paired")
        try {
            keep(new, open, mac(second, "aidirectio device\n$key"))
            kept.edit().putBoolean("open$new", open).commit()
            send(host, "/api/keys", JSONObject().put("key", key).put("old", proof(old) { "aidirectio keys\n$it\n$key" }))
            if (BuildConfig.TEST && loses) throw Problem("away")
        } catch (_: UserNotAuthenticatedException) {
            delete(new)
            throw Problem("locked")
        } catch (problem: Problem) {
            // Without an answer, nobody knows which pair is good now. The next time to sign in tells.
            if (problem.word !in UNSURE) delete(new)
            // It has just signed in, so this is no reason to forget the computer.
            throw if (problem.word == "not-paired") Problem("failed") else problem
        }
        use(new)
    }

    /** From now on this pair is the good one. */
    private fun use(new: String) {
        val old = if (new.isEmpty()) "2" else ""
        kept.edit().putString("slot", new).remove("open$old").commit()
        delete(old)
    }

    /** Asks to be added, and shows the number that the owner has to compare. */
    suspend fun pair(code: String, shown: (String) -> Unit) = withContext(Dispatchers.IO) {
        val host = Link.home(code)
        if (host.isEmpty()) throw Problem("other-code")
        val secret = SecretKeySpec(from64(code.substringAfter("#p=")), HMAC)
        val key = to64(newKey("", false))
        val name = Build.MODEL.filterNot(Char::isISOControl).trim().take(20).ifEmpty { "Android Phone" }
        val asking = JSONObject().put("key", key).put("name", name).put("proof", to64(mac(secret, "aidirectio pair\n$key\n$name")))
        val digits = (ByteBuffer.wrap(mac(secret, "aidirectio number\n$key\n$name")).int.toLong() and 0xffffffffL) % 1_000_000
        while (true) {
            val answer = JSONObject(send(host, "/api/pair", asking))
            if (answer.has("device")) {
                keep("", false, mac(secret, "aidirectio device\n$key"))
                kept.edit().putString("host", host).putString("id", answer.getString("device")).commit()
                break
            }
            withContext(Dispatchers.Main) { shown(digits.toString().padStart(6, '0')) }
            delay(1000)
        }
    }

    override suspend fun models(): List<Model> = withContext(Dispatchers.IO) {
        val all = JSONArray(signedIn { send(host, "/api/models", null) })
        List(all.length()) { all.getJSONObject(it).run { Model(getString("source"), getString("name"), getString("title")) } }
    }

    /** Does something with the chats that are saved at home. This phone keeps nothing of them. */
    override suspend fun chats(wish: String, about: JSONObject): JSONObject = withContext(Dispatchers.IO) {
        val body = JSONObject().put(wish, about)
        JSONObject(signedIn { send(host, "/api/chats", body) })
    }

    /** Asks a question in a chat that is saved at home, in a new one without an `id`. Without `text`, the last one again. */
    override suspend fun askSaved(model: Model, think: Boolean, id: String, text: String?, heard: (JSONObject) -> Unit) {
        val body = JSONObject().put("source", model.source).put("name", model.name).put("think", think)
        if (id.isNotEmpty()) body.put("id", id)
        if (text != null) body.put("text", text)
        listen("/api/chats/ask", body, heard)
    }

    /** Asks a question that is saved nowhere. */
    override suspend fun ask(model: Model, think: Boolean, said: List<Message>, heard: (JSONObject) -> Unit) {
        val messages = JSONArray(said.map { JSONObject().put("role", if (it.mine) "user" else "assistant").put("content", it.text) })
        val body = JSONObject().put("source", model.source).put("name", model.name).put("think", think).put("messages", messages)
        listen("/api/chat", body, heard)
    }

    /** `heard` gets the answer piece by piece. */
    private suspend fun listen(path: String, body: JSONObject, heard: (JSONObject) -> Unit) = coroutineScope {
        val text = body.toString()
        val lines = Channel<String>(Channel.UNLIMITED)
        launch(Dispatchers.IO) {
            try {
                signedIn {
                    ensureActive()
                    val problem = Link.talk(host, path, text) { lines.trySend(it) }
                    if (problem.isNotEmpty()) throw Problem(problem)
                }
                lines.close()
            } catch (error: Exception) {
                lines.close(error)
            }
        }
        try {
            for (line in lines) heard(JSONObject(line))
        } finally {
            Link.hangUp()
        }
    }

    /** Signs in first if that is needed. It needs the keys, and so somebody who has just unlocked them. */
    private fun <T> signedIn(ask: () -> T): T = try {
        ask()
    } catch (problem: Problem) {
        if (problem.word != "sign-in") throw problem
        signIn()
        ask()
    }

    /** Signs a fresh question from the computer with both keys. */
    private fun proof(slot: String, text: (String) -> String): JSONObject {
        val challenge = JSONObject(send(host, "/api/challenge", JSONObject())).getString("challenge")
        val key = store.getKey(FIRST + slot, null) as? PrivateKey ?: throw Problem("not-paired")
        val second = store.getKey(SECOND + slot, null) as? SecretKey ?: throw Problem("not-paired")
        val signature = Signature.getInstance("SHA256withECDSA").run { initSign(key); update(text(challenge).toByteArray()); sign() }
        return JSONObject().put("device", id).put("challenge", challenge)
            .put("signature", to64(plain(signature))).put("proof", to64(mac(second, text(challenge))))
    }

    private fun signInWith(slot: String) {
        send(host, "/api/session", proof(slot) { "aidirectio session\n$it" })
    }

    private fun signIn() = try {
        val unsure = store.containsAlias(SECOND + other)
        try {
            signInWith(slot)
            if (unsure) use(slot)
        } catch (problem: Problem) {
            // The computer took the new keys, but its answer got lost.
            if (problem.word != "not-paired" || !unsure) throw problem
            signInWith(other)
            use(other)
        }
        Unit
    } catch (_: UserNotAuthenticatedException) {
        throw Problem("locked")
    } catch (_: KeyPermanentlyInvalidatedException) {
        // The screen lock was switched off meanwhile, and Android then destroys such keys.
        throw Problem("not-paired")
    }

    private fun send(host: String, path: String, body: JSONObject?): String {
        val answer = JSONObject(Link.send(host, path, body?.toString() ?: ""))
        answer.getString("problem").let { if (it.isNotEmpty()) throw Problem(it) }
        return answer.getString("text")
    }

    /** A new key pair in the phone's secure hardware. It never leaves it, and works only shortly after an unlock, unless `open`. */
    private fun newKey(slot: String, open: Boolean): ByteArray {
        fun make(strongest: Boolean): ECPublicKey {
            val about = KeyGenParameterSpec.Builder(FIRST + slot, PURPOSE_SIGN).setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(DIGEST_SHA256).setIsStrongBoxBacked(strongest)
                .apply { if (!open) setUserAuthenticationRequired(true).setUserAuthenticationParameters(UNLOCKED, WAYS) }.build()
            return KeyPairGenerator.getInstance("EC", "AndroidKeyStore").run { initialize(about); generateKeyPair().public as ECPublicKey }
        }
        val key = try { make(true) } catch (_: StrongBoxUnavailableException) { make(false) }
        return byteArrayOf(4) + bytes32(key.w.affineX) + bytes32(key.w.affineY)
    }

    /** The second key came from the QR code. A quantum computer can't forge what it proves. */
    private fun keep(slot: String, open: Boolean, second: ByteArray) {
        val about = KeyProtection.Builder(PURPOSE_SIGN).setDigests(DIGEST_SHA256)
            .apply { if (!open) setUserAuthenticationRequired(true).setUserAuthenticationParameters(UNLOCKED, WAYS) }.build()
        store.setEntry(SECOND + slot, KeyStore.SecretKeyEntry(SecretKeySpec(second, HMAC)), about)
        second.fill(0)
    }

    companion object {
        /** With these, a wish may have arrived at home, but its answer didn't come back. */
        val UNSURE = setOf("away", "failed")
        /** For tests: the answer about new keys gets lost on the way. */
        var loses = false
        private const val FIRST = "device"
        private const val SECOND = "second"
        private const val HMAC = "HmacSHA256"
        /** For so many seconds after an unlock the keys can be used. The first way to a sleeping computer takes a while. */
        private const val UNLOCKED = 120
        private const val WAYS = AUTH_BIOMETRIC_STRONG or AUTH_DEVICE_CREDENTIAL
    }
}

private fun to64(data: ByteArray): String = Base64.encodeToString(data, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
private fun from64(text: String): ByteArray = Base64.decode(text, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
private fun mac(key: SecretKey, text: String): ByteArray = Mac.getInstance("HmacSHA256").run { init(key); doFinal(text.toByteArray()) }

/** A number as exactly 32 bytes. */
internal fun bytes32(number: BigInteger): ByteArray {
    val all = number.toByteArray()
    return if (all.size > 32) all.copyOfRange(all.size - 32, all.size) else ByteArray(32 - all.size) + all
}

/** Android packs the two numbers of a signature (DER); the gateway wants them side by side. */
internal fun plain(packed: ByteArray): ByteArray {
    fun number(at: Int) = BigInteger(packed.copyOfRange(at + 2, at + 2 + packed[at + 1]))
    return bytes32(number(2)) + bytes32(number(4 + packed[3]))
}
