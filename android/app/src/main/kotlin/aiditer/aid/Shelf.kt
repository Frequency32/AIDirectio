package aiditer.aid

import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.SecureRandom
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** The chats with this phone's own models, each in an encrypted file. Speaks like the computer at home: see Side. */
class Shelf(private val folder: File, private val vault: Vault) {
    /** Open chats, only while AIDIter is unlocked. */
    private val all = LinkedHashMap<String, JSONObject>()
    private var read = false

    @Synchronized
    fun forget() {
        all.clear()
        read = false
    }

    private fun place(id: String): File {
        if (!id.matches(Regex("[0-9a-f]{32}"))) throw Problem("chat-gone")
        return File(folder, id)
    }

    private fun read() {
        if (read) return
        folder.mkdirs()
        for (file in folder.listFiles().orEmpty()) {
            if (file.name.endsWith(".new")) { file.delete(); continue }
            // A damaged one stays where it is, and the others can be used.
            try { all[file.name] = JSONObject(String(vault.unseal(file.readBytes(), file.name))) } catch (_: GeneralSecurityException) { } catch (_: JSONException) { } catch (_: IOException) { }
        }
        read = true
    }

    private fun write(id: String, chat: JSONObject) {
        chat.put("changed", System.currentTimeMillis())
        val new = File(folder, "$id.new")
        try {
            new.writeBytes(vault.seal(chat.toString().toByteArray(), id))
            if (!new.renameTo(place(id))) throw IOException()
        } catch (_: IOException) {
            new.delete()
            throw Problem("chat-disk")
        }
        all[id] = chat
    }

    private fun get(id: String) = all[id] ?: throw Problem("chat-gone")
    private fun messages(chat: JSONObject) = chat.getJSONArray("messages").let { list -> List(list.length()) { list.getJSONObject(it) } }

    @Synchronized
    fun wish(wish: String, about: JSONObject): JSONObject {
        read()
        val id = about.optString("id")
        when (wish) {
            "list" -> return list(all.entries.map { it to "" })
            "search" -> {
                val words = about.getString("words").trim()
                return list(all.entries.mapNotNull { one ->
                    val place = messages(one.value).firstNotNullOfOrNull { snippet(it.getString("text"), words) }
                    if (place != null || one.value.getString("name").contains(words, true)) one to place.orEmpty() else null
                })
            }
            "open" -> return JSONObject(get(id).toString())
            "rename" -> write(id, get(id).put("name", about.getString("name").trim().take(80)))
            "delete" -> { place(id).delete(); all.remove(id) }
        }
        return JSONObject()
    }

    private fun list(some: List<Pair<Map.Entry<String, JSONObject>, String>>) = JSONObject().put("chats", JSONArray(
        some.sortedByDescending { it.first.value.optLong("changed") }.map { (one, place) -> JSONObject().put("id", one.key).put("name", one.value.getString("name")).put("place", place) },
    ))

    /** Saves a question, in a new chat without an `id`. Gives the chat's id. */
    @Synchronized
    fun add(id: String, text: String?): String {
        read()
        if (id.isNotEmpty() && text == null) return id.also(::get)
        val question = text ?: throw Problem("failed")
        val place = id.ifEmpty { ByteArray(16).also(SecureRandom()::nextBytes).joinToString("") { "%02x".format(it) } }
        val chat = if (id.isEmpty()) JSONObject().put("name", name(question)).put("messages", JSONArray()) else JSONObject(get(id).toString())
        chat.getJSONArray("messages").put(JSONObject().put("role", "user").put("text", question))
        write(place, chat)
        return place
    }

    @Synchronized
    fun keep(id: String, text: String, model: Model) {
        read()
        val chat = JSONObject(get(id).toString())
        chat.getJSONArray("messages").put(JSONObject().put("role", "assistant").put("text", text))
        write(id, chat.put("model", JSONObject().put("source", model.source).put("name", model.name)))
    }

    @Synchronized
    fun said(id: String): List<Message> {
        read()
        return messages(get(id)).map { Message(it.getString("role") == "user", it.getString("text")) }
    }

    /** Also the ones that can't be opened any more. */
    @Synchronized
    fun clear() {
        folder.listFiles().orEmpty().forEach(File::delete)
        forget()
    }
}

/** The name of a new chat: how its first question begins. */
internal fun name(question: String): String {
    val line = question.trim().lineSequence().first().trim()
    if (line.length <= 48) return line
    val cut = line.take(48)
    return cut.substringBeforeLast(' ', cut).trimEnd(',', '.', ';', ':') + "…"
}

/** The words around what was searched, or null. */
internal fun snippet(text: String, words: String): String? {
    val at = text.indexOf(words, ignoreCase = true)
    if (at < 0) return null
    val from = (at - 30).coerceAtLeast(0)
    val to = (at + words.length + 60).coerceAtMost(text.length)
    return (if (from > 0) "…" else "") + text.substring(from, to).replace('\n', ' ') + (if (to < text.length) "…" else "")
}
