package aiditer.aid

import aiditer.aid.engine.EngineService
import aiditer.aid.engine.IEngine
import aiditer.aid.engine.IHeard
import aiditer.aid.engine.Processor
import android.app.ActivityManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.IBinder
import android.os.ParcelFileDescriptor
import android.os.RemoteException
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject

/** Where the AI runs: at home, or on this phone. Both speak the gateway's words, so the chat is the same for both. */
interface Side {
    suspend fun models(): List<Model>
    suspend fun chats(wish: String, about: JSONObject = JSONObject()): JSONObject
    /** Asks a question in a saved chat, in a new one without an `id`. Without `text`, the last one again. */
    suspend fun askSaved(model: Model, think: Boolean, id: String, text: String?, heard: (JSONObject) -> Unit)
    /** Asks a question that is saved nowhere. */
    suspend fun ask(model: Model, think: Boolean, said: List<Message>, heard: (JSONObject) -> Unit)
}

/** This phone. Its models run in EngineService, a process without internet, files or keys. */
class Local(private val context: Context, val vault: Vault) : Side {
    private val shelf = Shelf(File(context.filesDir, "chats"), vault)
    private var link: ServiceConnection? = null
    private var engine: IEngine? = null
    /** What the engine has loaded. */
    private var loaded = ""

    private val words = if (Library.memory > 10L * 1024 * 1024 * 1024) 8192 else 4096

    override suspend fun models() = Library.stored.map { Model("phone", it.id, it.title) }

    override suspend fun chats(wish: String, about: JSONObject): JSONObject = withContext(Dispatchers.IO) { shelf.wish(wish, about) }

    override suspend fun askSaved(model: Model, think: Boolean, id: String, text: String?, heard: (JSONObject) -> Unit) {
        val (chat, said) = withContext(Dispatchers.IO) { shelf.add(id, text).let { it to shelf.said(it) } }
        heard(JSONObject().put("chat", JSONObject().put("id", chat)))
        val written = StringBuilder()
        try {
            ask(model, think, said) { piece -> written.append(piece.optString("text")); heard(piece) }
        } finally {
            // Also what was written before somebody stopped it.
            if (written.isNotBlank()) withContext(NonCancellable + Dispatchers.IO) {
                val good = try { shelf.keep(chat, written.toString().trim(), model); true } catch (_: Problem) { false }
                withContext(Dispatchers.Main) { runCatching { heard(JSONObject().put("saved", good)) } }
            }
        }
    }

    override suspend fun ask(model: Model, think: Boolean, said: List<Message>, heard: (JSONObject) -> Unit) = coroutineScope {
        val one = Library.stored.find { it.id == model.name } ?: throw Problem("no-model")
        val pieces = Channel<JSONObject>(Channel.UNLIMITED)
        val work = launch(Dispatchers.IO) {
            try {
                val engine = load(one)
                var from = 0
                var end: String
                while (true) {
                    while (from < said.size && !said[from].mine) from++
                    val some = said.drop(from)
                    end = engine.ask(some.map { if (it.mine) 1 else 2 }.toIntArray(), some.map(Message::text), think && engine.thinks(), words, 0.7f, object : IHeard.Stub() {
                        override fun heard(thinking: ByteArray, text: ByteArray) {
                            if (thinking.isNotEmpty()) pieces.trySend(JSONObject().put("thinking", String(thinking)))
                            if (text.isNotEmpty()) pieces.trySend(JSONObject().put("text", String(text)))
                        }
                    }).substringBefore(' ')
                    // The model can't keep so much in mind: without the oldest question and its answer, then.
                    if (end == "long" && some.size > 2) from++ else break
                }
                // The last pieces come on another way than the end.
                delay(60)
                when (end) {
                    "done", "length", "stopped" -> pieces.send(JSONObject().put("done", JSONObject().put("cut_off", end == "length").put("shortened", from > 0)))
                    "long" -> throw Problem("message-too-long")
                    else -> throw Problem("answer-broke")
                }
                pieces.close()
            } catch (_: RemoteException) {
                // The process is gone. Nearly always, Android needed the memory.
                away()
                pieces.close(Problem("phone-memory"))
            } catch (error: Exception) {
                pieces.close(error)
            }
        }
        try {
            for (piece in pieces) heard(piece)
        } finally {
            withContext(NonCancellable) {
                // Until it is heard: the engine may be just between two things. Not `isActive`, which is over as soon as it is cancelled.
                while (!work.isCompleted) { runCatching { engine?.halt() }; withTimeoutOrNull(100) { work.join() } }
            }
        }
    }

    private suspend fun load(model: Stored): IEngine {
        val engine = engine ?: bind()
        if (loaded == model.id) return engine
        loaded = ""
        val free = ActivityManager.MemoryInfo().also { context.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }.availMem
        // Rearranged numbers are read up to four times faster, but Android can't take that memory back when it's short.
        val repack = model.heavy < free + 512L * 1024 * 1024
        val file = try { ParcelFileDescriptor.open(Library.file(model.id), ParcelFileDescriptor.MODE_READ_ONLY) } catch (_: IOException) { throw Problem("no-model") }
        val word = file.use { engine.load(Processor.kind, it, words, Processor.quick, Processor.strong, repack) }
        if (word == "stopped") throw kotlinx.coroutines.CancellationException()
        if (word.isNotEmpty()) throw Problem(if (word == "memory") "phone-memory" else "model-not-starting")
        loaded = model.id
        return engine
    }

    private suspend fun bind(): IEngine {
        val there = CompletableDeferred<IEngine>()
        val new = object : ServiceConnection {
            override fun onServiceConnected(name: ComponentName, binder: IBinder) { there.complete(IEngine.Stub.asInterface(binder)) }
            override fun onServiceDisconnected(name: ComponentName) { if (link === this) away() }
        }
        withContext(Dispatchers.Main) {
            link = new
            if (!context.bindService(Intent(context, EngineService::class.java), new, Context.BIND_AUTO_CREATE or Context.BIND_IMPORTANT)) there.completeExceptionally(Problem("model-not-starting"))
        }
        return (withTimeoutOrNull(15_000) { there.await() } ?: run { away(); throw Problem("model-not-starting") }).also { engine = it }
    }

    /** Ends the engine, and with it everything it has in mind. Its memory is free again. */
    fun away() {
        link?.let { runCatching { context.unbindService(it) } }
        link = null
        engine = null
        loaded = ""
    }

    val busyWith get() = loaded

    fun lock() {
        away()
        shelf.forget()
        vault.lock()
    }

    suspend fun deleteAll() = withContext(Dispatchers.IO) { shelf.clear() }
}
