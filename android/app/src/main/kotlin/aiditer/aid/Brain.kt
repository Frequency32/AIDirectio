package aiditer.aid

import android.app.Application
import android.app.KeyguardManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.SystemClock
import android.util.Base64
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

enum class Step {
    NoLock, Locked, Choose, Starting, SignIn, Approval, Nearby, Scan, Number, Opening, Trouble, Chat,
    /** Setting up models on this phone. */
    SetPhone, SetSource, SetList, SetHub, SetDone,
    Settings, Models, Hub, Looks, Privacy, Device, System, Licenses;

    val sets get() = this in SetPhone..SetDone
}

/** What was measured about the way home. */
class Way(val tunnelSafe: Boolean, val pageSafe: Boolean, val direct: Boolean)

/** What the app knows and does. The screens only show it. */
class Brain(application: Application) : AndroidViewModel(application) {
    private val keeper = Keeper(application)
    private val home = Home(application)
    private val local: Local
    val news = News(application, viewModelScope)
    private val small = application.getSharedPreferences("app", Context.MODE_PRIVATE)
    private val ways = application.getSystemService(ConnectivityManager::class.java)
    /** Starting and stopping Tailscale takes turns. */
    private val turns = Executors.newSingleThreadExecutor().asCoroutineDispatcher()

    private var secure by mutableStateOf(true)
    /** Whether the app asks who is there. Its keys then work only after an unlock. */
    var verify by mutableStateOf(true)
        private set
    /** The keys are being replaced. */
    var changing by mutableStateOf(false)
        private set
    /** What went wrong with that. */
    var unchanged by mutableStateOf("")
        private set
    private var locked by mutableStateOf(true)
    var paired by mutableStateOf(home.paired)
        private set
    /** A page over the chats, or null. */
    private var place by mutableStateOf<Step?>(null)
    /** Where the AI runs: "phone", "home", or nothing before the user has chosen. */
    var where by mutableStateOf(small.getString("where", "").orEmpty())
        private set
    val onPhone get() = where == "phone"
    private val side: Side get() = if (onPhone) local else home
    /** The page of the setup for models on this phone. */
    private var setup by mutableStateOf(Step.SetPhone)
    /** That setup was finished once. */
    private var set by mutableStateOf(small.getBoolean("set", false))
    /** New chats are saved nowhere. */
    var secretFirst by mutableStateOf(small.getBoolean("secret", false))
        private set
    /** This chat is saved nowhere, because the user wants it that way. */
    var secret by mutableStateOf(false)
        private set
    /** Whether such a chat is possible. At home, the computer decides. */
    val maySecret get() = onPhone || homeSecret && unsaved.isEmpty()
    private var homeSecret by mutableStateOf(false)
    /** Home saves chats, and doesn't allow others for this phone. */
    val mustSave get() = !onPhone && !homeSecret && opened && unsaved.isEmpty()
    /** What was kept can't be opened any more, because the phone's screen lock was removed. */
    var lost by mutableStateOf(false)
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
    /** "light", "dark", or nothing for the same as the phone. */
    var theme by mutableStateOf(small.getString("theme", "").orEmpty())
        private set
    /** Pictures of the app are allowed. */
    var pictures by mutableStateOf(small.getBoolean("pictures", false))
        private set
    /** After so many seconds elsewhere, the app asks again who is there. */
    var rest by mutableStateOf(small.getInt("rest", 60).takeIf { it in RESTS } ?: 60)
        private set
    var page by mutableStateOf("")
        private set
    var number by mutableStateOf("")
        private set
    /** A word from the gateway or this app; Words.kt has the text for it. */
    var trouble by mutableStateOf("")
        private set
    private var homeModels by mutableStateOf(emptyList<Model>())
    private var homeModel by mutableStateOf(0)
    val models get() = if (onPhone) Library.stored.map { Model("phone", it.id, it.title) } else homeModels
    var model: Int
        get() = if (onPhone) Library.stored.indexOfFirst { it.id == Library.used } else homeModel
        set(place) { if (onPhone) Library.stored.getOrNull(place)?.let { Library.use(it.id) } else homeModel = place }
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
            locked -> Step.Locked
            where.isEmpty() -> Step.Choose
            onPhone -> if (place != null) place!! else if (!set || models.isEmpty()) setup else Step.Chat
            stage == "sign-in" -> if (page.isEmpty()) Step.Starting else Step.SignIn
            stage == "approval" -> Step.Approval
            trouble.isNotEmpty() -> place ?: Step.Trouble
            stage != "connected" -> Step.Starting
            !nearby -> Step.Nearby
            !paired -> if (number.isEmpty()) Step.Scan else Step.Number
            !opened -> Step.Opening
            else -> place ?: Step.Chat
        }

    private val network = object : ConnectivityManager.NetworkCallback() {
        override fun onLinkPropertiesChanged(network: Network, about: LinkProperties) {
            val name = about.interfaceName ?: return
            viewModelScope.launch(turns) { Link.networkChanged(name) }
        }
    }

    init {
        Library.begin(application)
        local = Local(application, Vault(application))
        sync()
        locked = verify
        if (!locked) unlock()
        secret = secretFirst && maySecret
        loose = secret
        ways.registerDefaultNetworkCallback(network)
    }

    override fun onCleared() {
        ways.unregisterNetworkCallback(network)
        local.away()
        turns.executor.execute { Link.stop() }
    }

    /** Runs while the app is on the screen. */
    suspend fun watch() {
        secure = getApplication<Application>().getSystemService(KeyguardManager::class.java).isDeviceSecure
        if (verify && left != 0L && SystemClock.elapsedRealtime() - left > rest * 1000L) lock()
        left = 0
        while (true) {
            if (where == "home" && step != Step.NoLock && (!locked || paired)) {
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
            if (onPhone && !locked && !opened) { opened = true; look() }
            if (!locked && where.isNotEmpty()) news.look()
            delay(700)
        }
    }

    fun leave() {
        left = SystemClock.elapsedRealtime()
        if (rest == 0 && verify && !locked) lock()
    }

    /** Opens the settings, the page about this phone, or goes back to the chats. */
    fun go(to: Step?) {
        place = to
        unchanged = ""
        news.quiet()
    }

    private fun lock() {
        stop()
        if (where == "home") Link.leave()
        local.lock()
        Library.token = ""
        locked = true
        opened = false
    }

    private val open get() = if (home.paired) home.open else local.vault.open

    private fun sync() {
        verify = !open
    }

    fun unlock() {
        try {
            if (!local.vault.unlock(open)) { lost = true; viewModelScope.launch { local.deleteAll() } }
            // The keys for home were changed or made anew meanwhile.
            local.vault.change(open)
            Library.token = small.getString("token", null)?.let { runCatching { String(local.vault.unseal(Base64.decode(it, Base64.NO_WRAP), "token")) }.getOrNull() }.orEmpty()
        } catch (_: Problem) {
            locked = true
            return
        }
        locked = false
        trouble = ""
    }

    /** Switches between this phone and home. */
    fun choose(new: String) {
        if (new == where) return
        viewModelScope.launch {
            stop()
            answering?.join()
            clear()
            chats = emptyList()
            found = null
            unsaved = ""
            hint = ""
            trouble = ""
            opened = false
            place = null
            setup = Step.SetPhone
            if (where == "phone") local.away()
            if (where == "home") withContext(turns) { runCatching { Link.stop() } }
            stage = "starting"
            where = new
            small.edit().putString("where", new).apply()
        }
    }

    /** The pages of the setup. After the last one, the chat. */
    fun setUp(to: Step?) {
        if (to != null) { setup = to; return }
        set = true
        small.edit().putBoolean("set", true).apply()
        place = null
    }

    /** Before the chat can begin for the first time, or again without any model. */
    val first get() = !set

    fun keepToken(token: String) {
        Library.token = token
        small.edit().apply { if (token.isEmpty()) remove("token") else putString("token", Base64.encodeToString(local.vault.seal(token.toByteArray(), "token"), Base64.NO_WRAP)) }.apply()
    }

    fun beSecret(yes: Boolean) {
        if (said.isEmpty()) { secret = yes && maySecret; loose = secret }
    }

    fun beSecretFirst(yes: Boolean) {
        secretFirst = yes
        small.edit().putBoolean("secret", yes).apply()
        beSecret(yes)
    }

    /** All chats on this phone. Those at home stay. */
    fun deleteAll() {
        viewModelScope.launch {
            stop()
            answering?.join()
            local.deleteAll()
            if (onPhone) { clear(); look() }
        }
    }

    fun useWallpaper(yes: Boolean) {
        wallpaper = yes
        small.edit().putBoolean("wallpaper", yes).apply()
    }

    fun useTheme(name: String) {
        theme = name
        small.edit().putString("theme", name).apply()
    }

    fun allowPictures(yes: Boolean) {
        pictures = yes
        small.edit().putBoolean("pictures", yes).apply()
    }

    fun askAfter(seconds: Int) {
        rest = seconds
        small.edit().putInt("rest", seconds).apply()
    }

    /** Needs new keys, and so the computer at home. */
    fun askWho(yes: Boolean) {
        if (changing) return
        changing = true
        unchanged = ""
        viewModelScope.launch {
            try {
                if (paired) home.changeKeys(open = !yes)
                withContext(kotlinx.coroutines.Dispatchers.IO) { local.vault.change(!yes) }
            } catch (problem: Problem) {
                when (problem.word) {
                    "locked" -> lock()
                    "not-paired" -> { forget(); trouble = problem.word }
                    else -> unchanged = problem.word
                }
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                // The phone's key store refused.
                unchanged = "failed"
            } finally {
                sync()
                changing = false
            }
        }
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
                homeModels = try {
                    home.models()
                } catch (problem: Problem) {
                    if (problem.word != "away") throw problem
                    // The network may just have changed, so once more before anybody hears of it.
                    delay(1000)
                    home.models()
                }
                // An earlier change of the keys may have shown only now how it ended.
                sync()
                runCatching { local.vault.change(open) }
                homeModel = 0
                if (homeModels.isEmpty()) trouble = "no-model" else {
                    look()
                    opened = true
                    if (current.isNotEmpty()) refresh()
                }
            }
        }
    }

    /** Asks about the saved chats, wherever they are. Gives null if that didn't work, and then says why. */
    private suspend fun home(wish: String, about: JSONObject = JSONObject()): JSONObject? {
        try {
            return side.chats(wish, about).also { unsaved = ""; hint = "" }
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
        val answer = home("list") ?: return
        chats = listed(answer)
        // Before 0.5, AIDirectio didn't say so, and allowed it.
        homeSecret = answer.optBoolean("incognito", true)
        if (said.isEmpty() && secretFirst && !loose) beSecret(true)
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
            secret = false
            loose = false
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
                    side.askSaved(models[model], think, current, text, hear)
                } catch (problem: Problem) {
                    if (problem.word !in NOT_SAVING) throw problem
                    // It goes on without being saved, and the screen says so.
                    loose = true
                    kept = false
                    current = ""
                    notSaving(problem.word)
                }
                if (loose) side.ask(models[model], think, said.toList(), hear)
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
                // The next try may be saved again.
                if (word == "must-save" && said.isEmpty() && !secret) loose = false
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
        secret = secretFirst && maySecret
        loose = secret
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
        sync()
        place = null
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
        nearby = false
        where = ""
        small.edit().remove("nearby").remove("where").apply()
        viewModelScope.launch(turns) { try { Link.signOut() } catch (_: Exception) { Link.stop() } }
    }

    companion object {
        val RESTS = listOf(0, 60, 300, 900)
        /** With these, a phone can still chat. An older gateway knows nothing of saved chats. */
        private val NOT_SAVING = setOf("chats-away", "chats-not-allowed", "no-password-store", "password-store-locked", "chat-key-missing", "failed", "old-home")
    }
}
