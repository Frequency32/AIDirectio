package aidirectio.aid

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
class Home(context: Context) {
    private val kept = context.getSharedPreferences("home", Context.MODE_PRIVATE)
    private val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    val host get() = kept.getString("host", "") ?: ""
    private val id get() = kept.getString("id", "") ?: ""
    val paired get() = id.isNotEmpty()

    /** Forgets the computer and the keys for it. */
    fun forget() {
        Link.leave()
        kept.edit().clear().commit()
        for (key in listOf(FIRST, SECOND)) runCatching { store.deleteEntry(key) }
    }

    /** Asks to be added, and shows the number that the owner has to compare. */
    suspend fun pair(code: String, shown: (String) -> Unit) = withContext(Dispatchers.IO) {
        val host = Link.home(code)
        if (host.isEmpty()) throw Problem("other-code")
        val secret = SecretKeySpec(from64(code.substringAfter("#p=")), HMAC)
        val key = to64(newKey())
        val name = Build.MODEL.filterNot(Char::isISOControl).trim().take(20).ifEmpty { "Android Phone" }
        val asking = JSONObject().put("key", key).put("name", name).put("proof", to64(mac(secret, "aidirectio pair\n$key\n$name")))
        val digits = (ByteBuffer.wrap(mac(secret, "aidirectio number\n$key\n$name")).int.toLong() and 0xffffffffL) % 1_000_000
        while (true) {
            val answer = JSONObject(send(host, "/api/pair", asking))
            if (answer.has("device")) {
                keep(mac(secret, "aidirectio device\n$key"))
                kept.edit().putString("host", host).putString("id", answer.getString("device")).commit()
                break
            }
            withContext(Dispatchers.Main) { shown(digits.toString().padStart(6, '0')) }
            delay(1000)
        }
    }

    suspend fun models(): List<Model> = withContext(Dispatchers.IO) {
        val all = JSONArray(signedIn { send(host, "/api/models", null) })
        List(all.length()) { all.getJSONObject(it).run { Model(getString("source"), getString("name"), getString("title")) } }
    }

    /** Does something with the chats that are saved at home. This phone keeps nothing of them. */
    suspend fun chats(wish: String, about: JSONObject = JSONObject()): JSONObject = withContext(Dispatchers.IO) {
        val body = JSONObject().put(wish, about)
        JSONObject(signedIn { send(host, "/api/chats", body) })
    }

    /** Asks a question in a chat that is saved at home, in a new one without an `id`. Without `text`, the last one again. */
    suspend fun askSaved(model: Model, think: Boolean, id: String, text: String?, heard: (JSONObject) -> Unit) {
        val body = JSONObject().put("source", model.source).put("name", model.name).put("think", think)
        if (id.isNotEmpty()) body.put("id", id)
        if (text != null) body.put("text", text)
        listen("/api/chats/ask", body, heard)
    }

    /** Asks a question that is saved nowhere. */
    suspend fun ask(model: Model, think: Boolean, said: List<Message>, heard: (JSONObject) -> Unit) {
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

    private fun signIn() = try {
        val challenge = JSONObject(send(host, "/api/challenge", JSONObject())).getString("challenge")
        val text = "aidirectio session\n$challenge"
        val key = store.getKey(FIRST, null) as? PrivateKey ?: throw Problem("not-paired")
        val second = store.getKey(SECOND, null) as? SecretKey ?: throw Problem("not-paired")
        val signature = Signature.getInstance("SHA256withECDSA").run { initSign(key); update(text.toByteArray()); sign() }
        val answer = JSONObject().put("device", id).put("challenge", challenge)
            .put("signature", to64(plain(signature))).put("proof", to64(mac(second, text)))
        send(host, "/api/session", answer)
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

    /** A new key pair in the phone's secure hardware. It never leaves it, and works only shortly after an unlock. */
    private fun newKey(): ByteArray {
        fun make(strongest: Boolean): ECPublicKey {
            val about = KeyGenParameterSpec.Builder(FIRST, PURPOSE_SIGN).setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(DIGEST_SHA256).setUserAuthenticationRequired(true).setUserAuthenticationParameters(UNLOCKED, WAYS)
                .setIsStrongBoxBacked(strongest).build()
            return KeyPairGenerator.getInstance("EC", "AndroidKeyStore").run { initialize(about); generateKeyPair().public as ECPublicKey }
        }
        val key = try { make(true) } catch (_: StrongBoxUnavailableException) { make(false) }
        return byteArrayOf(4) + bytes32(key.w.affineX) + bytes32(key.w.affineY)
    }

    /** The second key came from the QR code. A quantum computer can't forge what it proves. */
    private fun keep(second: ByteArray) {
        val about = KeyProtection.Builder(PURPOSE_SIGN).setDigests(DIGEST_SHA256).setUserAuthenticationRequired(true).setUserAuthenticationParameters(UNLOCKED, WAYS).build()
        store.setEntry(SECOND, KeyStore.SecretKeyEntry(SecretKeySpec(second, HMAC)), about)
        second.fill(0)
    }

    private companion object {
        const val FIRST = "device"
        const val SECOND = "second"
        const val HMAC = "HmacSHA256"
        /** For so many seconds after an unlock the keys can be used. The first way to a sleeping computer takes a while. */
        const val UNLOCKED = 120
        const val WAYS = AUTH_BIOMETRIC_STRONG or AUTH_DEVICE_CREDENTIAL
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
