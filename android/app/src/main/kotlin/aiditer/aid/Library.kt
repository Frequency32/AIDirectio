package aiditer.aid

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.StatFs
import android.provider.OpenableColumns
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * A model that can be downloaded. `sum` is the fingerprint (SHA-256) of its file. `heavy` is how much memory it needs that
 * Android can't take back, measured where it isn't simply the size of the file. `kind` and `about` are for our own list.
 */
class Offer(val title: String, val repo: String, val version: String, val file: String, val bytes: Long, val sum: String, val heavy: Long = bytes, @StringRes val kind: Int = 0, @StringRes val about: Int = 0) {
    val id get() = sum.take(32)
}

/** A model on this phone. */
class Stored(val id: String, val title: String, val bytes: Long, val heavy: Long)

/** A download. `part` is from 0 to 1; `state` is waiting, loading, checking, paused, or a word for what went wrong. */
class Load(val title: String, val bytes: Long, val part: Float, val state: String) {
    val runs get() = state == "waiting" || state == "loading" || state == "checking"
}

private const val GIB = 1024L * 1024 * 1024

private fun qwen2(@StringRes kind: Int) = Offer("Qwen 3.5 2B", "unsloth/Qwen3.5-2B-GGUF", "f6d5376be1edb4d416d56da11e5397a961aca8ae", "Qwen3.5-2B-Q4_0.gguf", 1214873856, "cd70221bebaee0503e0f6717e174250cd7825aa88438b3aabec9ad55731d9bb1", kind = kind, about = R.string.about_small)
private fun gemma2(@StringRes kind: Int) = Offer("Gemma 4 E2B", "unsloth/gemma-4-E2B-it-GGUF", "0314792d7f1f7e229411f620751375812bb9faf2", "gemma-4-E2B-it-Q4_0.gguf", 3041378400, "31d3a3c630d4e71a7416498c42660dd3805066948acaec76a47e1ffac7010132", 1610612736, kind, R.string.about_balance)
private fun qwen4() = Offer("Qwen 3.5 4B", "unsloth/Qwen3.5-4B-GGUF", "e87f176479d0855a907a41277aca2f8ee7a09523", "Qwen3.5-4B-Q4_0.gguf", 2583221408, "298fcb5fe7a77ccc79745ae24751560c5ac56874caff4bb39b1f2055bd72b8bb", kind = R.string.kind_smart, about = R.string.about_smart)
private fun gemma4() = Offer("Gemma 4 E4B", "unsloth/gemma-4-E4B-it-GGUF", "bfc15c382204943c3a8fff0c750b94ae2364d7a3", "gemma-4-E4B-it-Q4_0.gguf", 4836002944, "4a403d2e4d80281063e4f517b1c061ded8476b4011a4fc2ba7dbff707075547e", 2952790016, R.string.kind_smart, R.string.about_smart)
private fun qwen0() = Offer("Qwen 3.5 0.8B", "unsloth/Qwen3.5-0.8B-GGUF", "6ab461498e2023f6e3c1baea90a8f0fe38ab64d0", "Qwen3.5-0.8B-Q4_0.gguf", 507154688, "444406ddd926550c724ec18d5120a9d40ded44908a063b0e66e9a7e5464c652c", about = R.string.about_tiny)

/**
 * The biggest file that a phone with so much memory can run. Measured on a Pixel 7: 3 GB is fine with 7.3 GB of memory.
 * Above 8 GB, no phone writes fast enough.
 */
internal fun biggest(memory: Long): Long = if (memory < 2.6 * GIB) 0 else minOf((memory * 0.43).toLong(), 8_000_000_000)

/** Our list for a phone with so much memory, the best first. One alone is called neither small nor smart. */
internal fun suited(memory: Long): List<Offer> {
    val most = biggest(memory)
    return when {
        most == 0L -> emptyList()
        // The smallest one invents a lot, so it is only for phones that can't do better.
        most < 3L * GIB / 2 -> listOf(qwen0())
        most < 3041378400 -> listOf(qwen2(0))
        most < 4836002944 -> listOf(gemma2(R.string.kind_balance), qwen2(R.string.kind_small), qwen4())
        else -> listOf(gemma2(R.string.kind_balance), qwen2(R.string.kind_small), gemma4())
    }
}

/** The models on this phone, and their downloads, which go on when the app isn't on the screen. */
object Library {
    private lateinit var context: Context
    private val small by lazy { context.getSharedPreferences("models", Context.MODE_PRIVATE) }
    private val folder by lazy { File(context.filesDir, "models").apply { mkdirs() } }
    private val ways by lazy { context.getSystemService(ConnectivityManager::class.java) }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    /** One after the other. */
    private val turn = Mutex()
    private val jobs = HashMap<String, Job>()

    var stored by mutableStateOf(emptyList<Stored>())
        private set
    /** The model that answers. */
    var used by mutableStateOf<String?>(null)
        private set
    val loads = mutableStateMapOf<String, Load>()
    var mobile by mutableStateOf(false)
        private set
    /** For Hugging Face, or nothing. Saved by the Brain, which can encrypt it. */
    var token = ""

    val memory by lazy { ActivityManager.MemoryInfo().also { context.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }.totalMem }
    val offers by lazy { suited(memory) }
    val free get() = StatFs(folder.path).availableBytes
    /** What is being used is paid for by size, as with most mobile data. */
    val metered get() = ways.isActiveNetworkMetered

    fun begin(from: Context) {
        if (::context.isInitialized) return
        context = from.applicationContext
        mobile = small.getBoolean("mobile", false)
        val list = JSONArray(small.getString("stored", "[]"))
        stored = List(list.length()) { list.getJSONObject(it).run { Stored(getString("id"), getString("title"), getLong("bytes"), getLong("heavy")) } }.filter { file(it.id).exists() }
        used = small.getString("used", null)?.takeIf { id -> stored.any { it.id == id } } ?: stored.firstOrNull()?.id
        // Downloads that broke off can go on.
        for (half in folder.listFiles { file -> file.name.endsWith(".part") }.orEmpty()) {
            val about = small.getString("load-" + half.name.removeSuffix(".part"), null)
            val offer = about?.let(::offer)
            if (offer == null) half.delete() else loads[offer.id] = Load(offer.title, offer.bytes, half.length().toFloat() / offer.bytes, "paused")
        }
        // What waits for Wi-Fi, or broke off without a connection, goes on by itself.
        ways.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onCapabilitiesChanged(network: Network, about: NetworkCapabilities) {
                val free = about.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                scope.launch { for ((id, load) in loads.toMap()) if (free && load.state == "needs-wifi" || (free || mobile) && load.state == "model-offline") goOn(id) }
            }
        })
    }

    fun file(id: String) = File(folder, "$id.gguf")
    private fun half(id: String) = File(folder, "$id.part")

    private fun save() {
        val list = JSONArray(stored.map { JSONObject().put("id", it.id).put("title", it.title).put("bytes", it.bytes).put("heavy", it.heavy) })
        small.edit().putString("stored", list.toString()).putString("used", used).apply()
    }

    fun use(id: String) {
        if (stored.none { it.id == id }) return
        used = id
        save()
    }

    fun delete(id: String) {
        file(id).delete()
        stored = stored.filter { it.id != id }
        if (used == id) used = stored.firstOrNull()?.id
        save()
    }

    fun useMobile(yes: Boolean) {
        mobile = yes
        small.edit().putBoolean("mobile", yes).apply()
    }

    private fun write(offer: Offer) = offer.run { JSONObject().put("title", title).put("repo", repo).put("version", version).put("file", file).put("bytes", bytes).put("sum", sum).put("heavy", heavy).toString() }
    private fun offer(text: String) = runCatching { JSONObject(text).run { Offer(getString("title"), getString("repo"), getString("version"), getString("file"), getLong("bytes"), getString("sum"), getLong("heavy")) } }.getOrNull()

    /** `anyway`: also with mobile data. */
    fun fetch(offer: Offer, anyway: Boolean = false) {
        small.edit().putString("load-" + offer.id, write(offer)).apply()
        start(offer.id, offer.title, offer.bytes, offer.heavy) { half, tell -> download(offer, half, anyway || mobile, tell) }
    }

    fun goOn(id: String, anyway: Boolean = false) {
        small.getString("load-$id", null)?.let(::offer)?.let { fetch(it, anyway) }
    }

    fun pause(id: String) {
        jobs[id]?.cancel()
    }

    /** Gives up a download. */
    fun drop(id: String) {
        val job = jobs[id]
        scope.launch {
            job?.cancel()
            job?.join()
            half(id).delete()
            small.edit().remove("load-$id").apply()
            loads.remove(id)
        }
    }

    /** Copies a file from the phone's storage. Gives a word if that makes no sense. */
    fun take(uri: Uri): String {
        val (name, size) = try {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { if (it.moveToFirst()) it.getString(0).orEmpty() to it.getLong(1) else null }
        } catch (_: RuntimeException) {
            null
        } ?: return "file-unreadable"
        val signs = ByteArray(4)
        val good = runCatching { context.contentResolver.openInputStream(uri)?.use { it.read(signs) } }.getOrNull() == 4 && String(signs) == "GGUF"
        if (!good) return "file-no-model"
        if (size > biggest(memory)) return "model-too-big"
        val id = "f" + System.currentTimeMillis().toString(16)
        start(id, title(name), size, size) { half, tell ->
            half.delete()
            try {
                (context.contentResolver.openInputStream(uri) ?: throw Problem("file-unreadable")).use { copy(it, half, 0, size, tell) { } }
            } catch (_: IOException) {
                half.delete()
                throw Problem("file-unreadable")
            }
        }
        return ""
    }

    private fun start(id: String, title: String, bytes: Long, heavy: Long, work: suspend (File, (Float, String) -> Unit) -> Unit) {
        if (jobs[id]?.isActive == true || stored.any { it.id == id }) return
        val half = half(id)
        val tell = { part: Float, state: String -> scope.launch { if (loads[id]?.runs == true) loads[id] = Load(title, bytes, part, state) }; Unit }
        loads[id] = Load(title, bytes, half.length().toFloat() / bytes, "waiting")
        // Keeps the app alive meanwhile.
        runCatching { context.startForegroundService(Intent(context, Fetcher::class.java)) }
        jobs[id] = scope.launch {
            var end = "paused"
            try {
                if (free < bytes - half.length() + GIB / 2) throw Problem("phone-full")
                turn.withLock { withContext(Dispatchers.IO) { work(half, tell); if (!half.renameTo(file(id))) throw Problem("phone-full") } }
                end = ""
            } catch (problem: Problem) {
                end = problem.word
            } catch (_: CancellationException) {
            } catch (_: IOException) {
                end = "phone-full"
            }
            if (end.isEmpty()) {
                loads.remove(id)
                small.edit().remove("load-$id").apply()
                stored = stored + Stored(id, title, bytes, heavy)
                if (used == null) used = id
                save()
            } else if (!half.exists() && id.startsWith("f")) loads[id] = Load(title, bytes, 0f, end)
            else loads[id] = Load(title, bytes, half.length().toFloat() / bytes, end)
        }
    }

    private suspend fun download(offer: Offer, half: File, anyway: Boolean, tell: (Float, String) -> Unit) {
        var tries = 0
        while (half.length() < offer.bytes) {
            if (metered && !anyway) throw Problem("needs-wifi")
            val before = half.length()
            try {
                Hub.open("/${offer.repo}/resolve/${offer.version}/${offer.file}", token, before).use { link ->
                    link.stream.use { copy(it, half, if (link.status == 206) before else 0, offer.bytes, tell) { if (metered && !anyway) throw Problem("needs-wifi") } }
                }
            } catch (_: IOException) {
                currentCoroutineContext().ensureActive()
                // As long as it goes on at all, it may break off often.
                if (half.length() > before) tries = 0
                if (++tries > 4) throw Problem("model-offline")
                delay(tries * 3000L)
            }
        }
        tell(1f, "checking")
        val sum = MessageDigest.getInstance("SHA-256")
        half.inputStream().use { from -> val piece = ByteArray(1 shl 20); while (true) { currentCoroutineContext().ensureActive(); val n = from.read(piece); if (n < 0) break; sum.update(piece, 0, n) } }
        if (sum.digest().joinToString("") { "%02x".format(it) } != offer.sum) {
            half.delete()
            throw Problem("model-not-genuine")
        }
    }

    private suspend fun copy(from: InputStream, to: File, at: Long, bytes: Long, tell: (Float, String) -> Unit, look: () -> Unit) {
        FileOutputStream(to, at > 0).use { file ->
            val piece = ByteArray(1 shl 17)
            var all = at
            var told = 0L
            while (true) {
                currentCoroutineContext().ensureActive()
                val n = from.read(piece)
                if (n < 0) break
                all += n
                // More than was promised is something else.
                if (bytes in 1..<all) throw Problem("model-not-genuine")
                file.write(piece, 0, n)
                val now = System.nanoTime()
                if (now - told > 200_000_000) { told = now; look(); tell(if (bytes > 0) all.toFloat() / bytes else 0f, "loading") }
            }
        }
    }
}

/** "Llama-3.2-3B-Instruct-Q4_K_M.gguf" reads better as "Llama 3.2 3B". */
internal fun title(name: String): String = name.substringAfterLast('/').replace(Regex("(?i)\\.gguf$|-GGUF$"), "")
    .replace(Regex("(?i)[-_.](I?Q\\d\\w*|F16|BF16|F32|UD|Instruct|it|imatrix)(?=[-_.]|$)"), "").replace('-', ' ').replace('_', ' ').trim().take(60).ifEmpty { "Model" }
