package aiditer.aid

import android.app.Application
import android.app.KeyguardManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.util.concurrent.Executors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import link.Link
import org.json.JSONObject

enum class Step { NoLock, Locked, Welcome, Starting, SignIn, Approval, Nearby, Scan, Number, Opening, Trouble, Chat }

/** What was measured about the way home. */
class Way(val tunnelSafe: Boolean, val pageSafe: Boolean, val direct: Boolean)

/** What the app knows and does. The screens only show it. */
class Brain(application: Application) : AndroidViewModel(application) {
    private val keeper = Keeper(application)
    private val home = Home(application)
    val news = News(application, viewModelScope)
    private val small = application.getSharedPreferences("app", Context.MODE_PRIVATE)
    private val ways = application.getSystemService(ConnectivityManager::class.java)
    /** Starting and stopping Tailscale takes turns. */
    private val turns = Executors.newSingleThreadExecutor().asCoroutineDispatcher()

    private var secure by mutableStateOf(true)
    private var locked by mutableStateOf(home.paired)
    private var paired by mutableStateOf(home.paired)
    private var welcomed by mutableStateOf(small.getBoolean("welcomed", false))
    private var nearby by mutableStateOf(small.getBoolean("nearby", false))
    private var stage by mutableStateOf("starting")
    private var opened by mutableStateOf(false)
    private var pairing: Job? = null
    private var opening: Job? = null
    private var answering: Job? = null
    private var left = 0L

    /** Material You: colours from the wallpaper instead of AIDirectio's own. */
    var wallpaper by mutableStateOf(small.getBoolean("wallpaper", false))
        private set
    var page by mutableStateOf("")
        private set
    var number by mutableStateOf("")
        private set
    /** A word from the gateway or this app; Words.kt has the text for it. */
    var trouble by mutableStateOf("")
        private set
    var models by mutableStateOf(emptyList<Model>())
        private set
    var model by mutableStateOf(0)
    var think by mutableStateOf(false)
    val said = mutableStateListOf<Message>()
    /** The answer that is being written, or null. */
    var answer by mutableStateOf<String?>(null)
        private set
    var thinking by mutableStateOf(false)
        private set
    /** Something to know about the last answer. */
    var note by mutableStateOf("")
        private set
    var draft by mutableStateOf("")
    /** The saved chat on the screen, or nothing for a new one. */
    var current by mutableStateOf("")
        private set
    /** Why chats can't be saved now, or nothing if they can. */
    var unsaved by mutableStateOf("")
        private set
    /** This chat began or went on without being saved. */
    var loose by mutableStateOf(false)
        private set
    var chats by mutableStateOf(emptyList<Listed>())
        private set
    /** What the search found, or null without a search. */
    var found by mutableStateOf<List<Listed>?>(null)
        private set
    /** What went wrong in the list of chats. */
    var hint by mutableStateOf("")
        private set
    private var searching: Job? = null
    private var showing: Job? = null
    /** The last question is saved but has no answer. */
    val unanswered get() = answer == null && current.isNotEmpty() && !loose && said.lastOrNull()?.mine == true
    var way by mutableStateOf<Way?>(null)
        private set
    val host get() = home.host.substringBefore('.')

    val step: Step
        get() = when {
            !secure -> Step.NoLock
            paired && locked -> Step.Locked
            !paired && !welcomed -> Step.Welcome
            stage == "sign-in" -> if (page.isEmpty()) Step.Starting else Step.SignIn
            stage == "approval" -> Step.Approval
            trouble.isNotEmpty() -> Step.Trouble
            stage != "connected" -> Step.Starting
            !nearby -> Step.Nearby
            !paired -> if (number.isEmpty()) Step.Scan else Step.Number
            !opened -> Step.Opening
            else -> Step.Chat
        }

    private val network = object : ConnectivityManager.NetworkCallback() {
        override fun onLinkPropertiesChanged(network: Network, about: LinkProperties) {
            val name = about.interfaceName ?: return
            viewModelScope.launch(turns) { Link.networkChanged(name) }
        }
    }

    init {
        ways.registerDefaultNetworkCallback(network)
    }

    override fun onCleared() {
        ways.unregisterNetworkCallback(network)
        turns.executor.execute { Link.stop() }
    }

    /** Runs while the app is on the screen. */
    suspend fun watch() {
        secure = getApplication<Application>().getSystemService(KeyguardManager::class.java).isDeviceSecure
        if (paired && left != 0L && SystemClock.elapsedRealtime() - left > REST) lock()
        while (true) {
            if (step != Step.NoLock && step != Step.Welcome) {
                val now = withContext(turns) {
                    try {
                        Link.start(keeper, getApplication<Application>().filesDir.resolve("tailscale").apply { mkdirs() }.path)
                        JSONObject(Link.state())
                    } catch (_: Exception) {
                        null
                    }
                }
                if (now == null) trouble = "no-tailscale" else {
                    stage = now.getString("stage")
                    page = now.getString("page")
                }
                if (stage == "connected" && paired && !locked && !opened && trouble.isEmpty()) open()
            }
            if (paired && !locked) news.look()
            delay(700)
        }
    }

    fun leave() {
        left = SystemClock.elapsedRealtime()
    }

    private fun lock() {
        stop()
        Link.leave()
        locked = true
        opened = false
    }

    fun unlock() {
        locked = false
        trouble = ""
    }

    fun useWallpaper(yes: Boolean) {
        wallpaper = yes
        small.edit().putBoolean("wallpaper", yes).apply()
    }

    fun begin() {
        welcomed = true
        small.edit().putBoolean("welcomed", true).apply()
    }

    fun nearbyAsked() {
        nearby = true
        small.edit().putBoolean("nearby", true).apply()
    }

    fun again() {
        trouble = ""
        number = ""
    }

    fun scanned(code: String) {
        if (pairing?.isActive == true) return
        again()
        pairing = viewModelScope.launch {
            guarded {
                home.pair(code) { number = it }
                paired = true
                // Its keys have to be unlocked once, so the first thing this phone does is ask who is there.
                locked = true
            }
            number = ""
        }
    }

    private fun open() {
        if (opening?.isActive == true) return
        opening = viewModelScope.launch {
            guarded {
                models = try {
                    home.models()
                } catch (problem: Problem) {
                    if (problem.word != "away") throw problem
                    // The network may just have changed, so once more before anybody hears of it.
                    delay(1000)
                    home.models()
                }
                model = 0
                if (models.isEmpty()) trouble = "no-model" else {
                    look()
                    opened = true
                    if (current.isNotEmpty()) refresh()
                }
            }
        }
    }

    /** Asks home about the saved chats. Gives null if that didn't work, and then says why. */
    private suspend fun home(wish: String, about: JSONObject = JSONObject()): JSONObject? {
        try {
            return home.chats(wish, about).also { unsaved = ""; hint = "" }
        } catch (problem: Problem) {
            when (problem.word) {
                "locked" -> lock()
                "not-paired" -> { forget(); trouble = problem.word }
                in NOT_SAVING -> notSaving(problem.word)
                else -> hint = problem.word
            }
            return null
        }
    }

    private fun notSaving(word: String) {
        unsaved = word
        chats = emptyList()
        found = null
        // The owner no longer wants this phone to see them.
        if (word == "chats-not-allowed" && current.isNotEmpty() && !loose) clear()
    }

    private suspend fun look() {
        home("list")?.let { chats = listed(it) }
    }

    private fun listed(answer: JSONObject): List<Listed> {
        val all = answer.getJSONArray("chats")
        return List(all.length()) { all.getJSONObject(it).run { Listed(getString("id"), getString("name"), optString("place")) } }
    }

    /** The computer may have changed something meanwhile. */
    fun refresh() {
        if (!opened) return
        viewModelScope.launch {
            look()
            val id = current
            if (id.isEmpty() || loose || answer != null || unsaved.isNotEmpty() || hint.isNotEmpty()) return@launch
            val chat = if (chats.any { it.id == id }) home("open", JSONObject().put("id", id)) ?: return@launch else null
            if (current != id || answer != null) return@launch
            if (chat == null) clear() else fill(chat)
        }
    }

    private fun fill(chat: JSONObject) {
        val all = chat.getJSONArray("messages")
        val now = List(all.length()) { all.getJSONObject(it).run { Message(getString("role") == "user", getString("text")) } }
        said.clear()
        said.addAll(now)
        if (chat.optBoolean("shortened")) note = "part"
    }

    /** Opens a saved chat; `done` is called once it is there. */
    fun show(id: String, done: () -> Unit) {
        showing?.cancel()
        showing = viewModelScope.launch {
            val chat = home("open", JSONObject().put("id", id)) ?: return@launch
            stop()
            answering?.join()
            clear()
            current = id
            fill(chat)
            chat.optJSONObject("model")?.let { last ->
                val place = models.indexOfFirst { it.source == last.getString("source") && it.name == last.getString("name") }
                if (place >= 0) model = place
            }
            done()
        }
    }

    fun search(words: String) {
        searching?.cancel()
        searching = viewModelScope.launch {
            if (words.isBlank()) { found = null; return@launch }
            delay(300)
            home("search", JSONObject().put("words", words))?.let { found = listed(it) }
        }
    }

    fun rename(id: String, name: String, words: String) {
        viewModelScope.launch {
            if (home("rename", JSONObject().put("id", id).put("name", name)) != null) { look(); search(words) }
        }
    }

    fun delete(id: String, words: String) {
        viewModelScope.launch {
            if (current == id) { stop(); answering?.join() }
            if (home("delete", JSONObject().put("id", id)) == null) return@launch
            if (current == id) clear()
            look()
            search(words)
        }
    }

    /** Does something that can go wrong at home. */
    private suspend fun guarded(work: suspend () -> Unit) {
        try {
            work()
        } catch (problem: Problem) {
            when (problem.word) {
                "locked" -> lock()
                "not-paired" -> { forget(); trouble = problem.word }
                else -> trouble = problem.word
            }
        }
    }

    /** Asks what was written, or the last question once more. It is saved at home if that is possible. */
    fun ask(again: Boolean = false) {
        val text = if (again) null else draft.trim()
        if (text?.isEmpty() == true || answering?.isActive == true) return
        showing?.cancel()
        if (text != null) {
            said += Message(true, text)
            draft = ""
        }
        note = ""
        answer = ""
        thinking = false
        answering = viewModelScope.launch {
            var written = ""
            var end: JSONObject? = null
            var word = ""
            // The question is safe at home.
            var kept = again
            try {
                val hear = { piece: JSONObject ->
                    piece.optJSONObject("chat")?.let { current = it.getString("id"); kept = true; unsaved = "" }
                    if (piece.has("saved") && !piece.getBoolean("saved")) note = "not-saved"
                    piece.optString("problem").let { if (it.isNotEmpty()) throw Problem(it) }
                    if (piece.optString("thinking").isNotEmpty()) thinking = true
                    piece.optString("text").let { if (it.isNotEmpty()) { written += it; thinking = false; answer = written } }
                    piece.optJSONObject("done")?.let { end = it }
                    Unit
                }
                if (!loose) try {
                    home.askSaved(models[model], think, current, text, hear)
                } catch (problem: Problem) {
                    if (problem.word !in NOT_SAVING) throw problem
                    // It goes on without being saved, and the screen says so.
                    loose = true
                    kept = false
                    current = ""
                    notSaving(problem.word)
                }
                if (loose) home.ask(models[model], think, said.toList(), hear)
                if (end == null) throw Problem("answer-broke")
                if (note.isNotEmpty()) Unit else if (end.optBoolean("cut_off")) note = "cut-off" else if (end.optBoolean("shortened")) note = "shortened"
            } catch (problem: Problem) {
                word = problem.word
            } catch (_: CancellationException) {
                // The user stopped it. What is there already stays.
            }
            if (written.isNotBlank()) said += Message(false, written) else if (!kept && text != null && said.isNotEmpty()) {
                said.removeAt(said.lastIndex)
                if (draft.isEmpty()) draft = text
            }
            answer = null
            when (word) {
                "locked" -> lock()
                "not-paired" -> { forget(); trouble = word }
                else -> if (word.isNotEmpty()) note = word
            }
            if (kept && opened) viewModelScope.launch { look() }
        }
    }

    fun stop() {
        answering?.cancel()
    }

    fun fresh() {
        viewModelScope.launch {
            stop()
            answering?.join()
            clear()
            draft = ""
            look()
        }
    }

    private fun clear() {
        said.clear()
        note = ""
        current = ""
        loose = false
    }

    fun measure() {
        way = null
        viewModelScope.launch {
            val now = withContext(kotlinx.coroutines.Dispatchers.IO) { JSONObject(Link.check(home.host)) }
            way = Way(now.getBoolean("tunnelSafe"), now.getBoolean("pageSafe"), now.getBoolean("direct"))
        }
    }

    private fun forget() {
        stop()
        home.forget()
        paired = false
        opened = false
        clear()
        chats = emptyList()
        found = null
        unsaved = ""
        hint = ""
        draft = ""
    }

    /** Takes this phone out of everything. */
    fun remove() {
        forget()
        stage = "starting"
        page = ""
        trouble = ""
        welcomed = false
        small.edit().clear().putBoolean("wallpaper", wallpaper).apply()
        viewModelScope.launch(turns) { try { Link.signOut() } catch (_: Exception) { Link.stop() } }
    }

    private companion object {
        /** After so long in the background, the app asks again who is there. */
        const val REST = 60_000L
        /** With these, a phone can still chat. An older gateway knows nothing of saved chats. */
        val NOT_SAVING = setOf("chats-away", "chats-not-allowed", "no-password-store", "password-store-locked", "chat-key-missing", "failed", "old-home")
    }
}
