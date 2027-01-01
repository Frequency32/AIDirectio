package aiditer.aid

import java.io.Closeable
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Something found on Hugging Face. `offer` is null if nothing in it runs on a phone. */
class Found(val name: String, val owner: String, val gated: Boolean, val offer: Offer?)

/** Hugging Face, where the models come from. It sees the phone's internet address, and what is searched and downloaded. */
object Hub {
    private const val HOME = "huggingface.co"

    class Link(private val link: HttpURLConnection) : Closeable {
        val status: Int = link.responseCode
        val stream: InputStream get() = link.inputStream
        override fun close() = link.disconnect()
    }

    /** Follows to where the file really lies. The token goes only to Hugging Face itself. */
    fun open(path: String, token: String, from: Long = 0): Link {
        var url = URL("https://$HOME$path")
        repeat(6) {
            if (url.protocol != "https") throw IOException("not encrypted")
            val link = (url.openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = 15_000
                readTimeout = 30_000
                setRequestProperty("User-Agent", "AIDIter")
                // Else Android asks for it packed, and then nobody knows its length.
                setRequestProperty("Accept-Encoding", "identity")
                if (token.isNotEmpty() && url.host == HOME) setRequestProperty("Authorization", "Bearer $token")
                if (from > 0) setRequestProperty("Range", "bytes=$from-")
            }
            when (link.responseCode) {
                200, 206 -> return Link(link)
                301, 302, 303, 307, 308 -> { url = URL(url, link.getHeaderField("Location") ?: throw IOException("nowhere")); link.disconnect() }
                401, 403 -> { link.disconnect(); throw Problem(if (token.isEmpty()) "needs-token" else "no-access") }
                404, 410, 416 -> { link.disconnect(); throw Problem("model-gone") }
                else -> { link.disconnect(); throw IOException("answer") }
            }
        }
        throw IOException("too many ways")
    }

    private fun text(path: String, token: String): String = open(path, token).use { it.stream.bufferedReader().use { from ->
        val all = CharArray(4_000_000)
        var n = 0
        while (n < all.size) { val more = from.read(all, n, all.size - n); if (more < 0) break; n += more }
        String(all, 0, n)
    } }

    /** Whether Hugging Face knows this token. */
    suspend fun knows(token: String): Boolean = withContext(Dispatchers.IO) {
        try { text("/api/whoami-v2", token); true } catch (problem: Problem) { false } catch (_: IOException) { throw Problem("model-offline") }
    }

    suspend fun search(words: String, token: String, most: Long): List<Found> = withContext(Dispatchers.IO) {
        try {
            val asked = URLEncoder.encode(words.trim().take(100), "UTF-8")
            val all = JSONArray(text("/api/models?search=$asked&filter=gguf&sort=downloads&limit=12&expand%5B%5D=gated&expand%5B%5D=sha", token))
            coroutineScope {
                List(all.length()) { all.getJSONObject(it) }.map { one -> async {
                    val repo = one.getString("id")
                    val gated = one.opt("gated").let { it != null && it != false }
                    val files = try { JSONArray(text("/api/models/$repo/tree/${one.getString("sha")}", token)) } catch (_: Problem) { JSONArray() }
                    Found(title(repo), repo.substringBefore('/'), gated, best(repo, one.getString("sha"), files, most))
                } }.awaitAll()
            }
        } catch (_: IOException) {
            throw Problem("model-offline")
        } catch (_: JSONException) {
            throw Problem("model-offline")
        }
    }

    /** The file that suits a phone: numbers of four bits, of the kind that phones read fastest. */
    internal fun best(repo: String, version: String, files: JSONArray, most: Long): Offer? {
        val good = List(files.length()) { files.getJSONObject(it) }.filter {
            val name = it.getString("path")
            name.endsWith(".gguf", true) && it.optJSONObject("lfs")?.optString("oid").orEmpty().length == 64 && SAFE.matches(name)
                // Parts of a bigger one, and what is only for pictures or for guessing ahead.
                && !Regex("-\\d{5}-of-\\d{5}|mmproj|imatrix|mtp|draft", RegexOption.IGNORE_CASE).containsMatchIn(name)
        }
        for (kind in KINDS) {
            val one = good.firstOrNull { it.getString("path").contains(kind, true) } ?: continue
            return Offer(title(repo), repo, version, one.getString("path"), one.getLong("size"), one.getJSONObject("lfs").getString("oid"))
        }
        return null
    }

    private val SAFE = Regex("[A-Za-z0-9._-]+")
    private val KINDS = listOf("Q4_0.gguf", "Q4_K_M.gguf", "Q4_K_S.gguf", "Q4_K_L.gguf", "IQ4_XS.gguf", "Q5_K_M.gguf", "Q3_K_M.gguf", "Q8_0.gguf")
}
