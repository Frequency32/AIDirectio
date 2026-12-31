package aiditer.aid

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.content.pm.PackageInstaller.SessionParams
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import link.Link
import org.json.JSONObject

/**
 * New versions of this app. Once a day it asks GitHub, unless the user switched that off. Nothing is installed without
 * a tap here and Android's own question. Android takes a new version only if it has the same signature as this one.
 */
class News(private val context: Context, private val scope: CoroutineScope) {
    private val small = context.getSharedPreferences("news", Context.MODE_PRIVATE)
    private val own = BuildConfig.VERSION_NAME
    private var asking = false

    var on by mutableStateOf(small.getBoolean("on", true))
        private set
    /** The newer version, or nothing. */
    var version by mutableStateOf(small.getString("version", "").orEmpty().takeIf { on && Link.isNewer(it, own) }.orEmpty())
        private set
    /** How much of it is here, from 0 to 1, or null. At 1, Android asks. */
    var progress by mutableStateOf<Float?>(null)
        private set
    var trouble by mutableStateOf("")
        private set

    /** What came of asking by hand: "asking", "current", "offline", or nothing. */
    var asked by mutableStateOf("")
        private set

    fun quiet() {
        if (asked != "asking") asked = ""
    }

    /** Asks now, also if the daily look is switched off, because the user wants to know. */
    fun check() {
        if (asking || progress != null) return
        asking = true
        asked = "asking"
        trouble = ""
        scope.launch {
            val answer = withContext(Dispatchers.IO) { JSONObject(Link.newest(own)) }
            asking = false
            if (answer.getString("problem").isNotEmpty()) { asked = "offline"; return@launch }
            version = answer.getString("version")
            asked = if (version.isEmpty()) "current" else ""
            small.edit().putLong("next", System.currentTimeMillis() + DAY).putString("version", version).apply()
        }
    }

    fun use(yes: Boolean) {
        on = yes
        if (!yes) version = ""
        // Switching it on asks at once.
        small.edit().putBoolean("on", yes).remove("version").remove("next").apply()
    }

    /** May be called often. */
    fun look() {
        val now = System.currentTimeMillis()
        // A time further away than a day comes from a clock that was wrong.
        if (!on || asking || progress != null || small.getLong("next", 0) in now..now + DAY) return
        asking = true
        scope.launch {
            val answer = withContext(Dispatchers.IO) { JSONObject(Link.newest(own)) }
            asking = false
            if (!on) return@launch
            val good = answer.getString("problem").isEmpty()
            if (good) version = answer.getString("version")
            small.edit().putLong("next", now + if (good) DAY else HOUR).putString("version", version).apply()
        }
    }

    fun update() {
        if (progress != null) return
        trouble = ""
        progress = 0f
        scope.launch {
            val file = File(context.cacheDir, "new.apk")
            val word = withContext(Dispatchers.IO) {
                try {
                    Link.fetch(own, file.path) { done, all -> progress = (done.toFloat() / all).coerceAtMost(0.99f); true }.ifEmpty { install(file); "" }
                } catch (_: IOException) {
                    "update-failed"
                } finally {
                    file.delete()
                }
            }
            if (word.isEmpty()) progress = 1f else end(word)
        }
    }

    private fun end(word: String) {
        progress = null
        trouble = word
    }

    /** Hands it to Android, which asks the user. If they agree, this app ends. */
    private fun install(file: File) {
        val installer = context.packageManager.packageInstaller
        // What an earlier try left behind.
        installer.mySessions.forEach { try { installer.abandonSession(it.sessionId) } catch (_: SecurityException) { } }
        val about = SessionParams(SessionParams.MODE_FULL_INSTALL).apply { setAppPackageName(context.packageName); setSize(file.length()) }
        val id = installer.createSession(about)
        val action = "${context.packageName}.INSTALLED"
        ContextCompat.registerReceiver(context, object : BroadcastReceiver() {
            override fun onReceive(here: Context, said: Intent) {
                if (said.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1) != id) return
                when (said.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                    PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                        val question = IntentCompat.getParcelableExtra(said, Intent.EXTRA_INTENT, Intent::class.java) ?: return
                        context.startActivity(question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                        return
                    }
                    PackageInstaller.STATUS_SUCCESS -> Unit
                    // They said no.
                    PackageInstaller.STATUS_FAILURE_ABORTED -> end("")
                    else -> end("update-failed")
                }
                context.unregisterReceiver(this)
            }
        }, IntentFilter(action), ContextCompat.RECEIVER_NOT_EXPORTED)
        installer.openSession(id).use { session ->
            session.openWrite("app", 0, file.length()).use { to -> file.inputStream().use { it.copyTo(to) }; session.fsync(to) }
            // Android adds the answer to it, so it has to be changeable. It names this app, so nobody else gets it.
            val back = PendingIntent.getBroadcast(context, id, Intent(action).setPackage(context.packageName), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE)
            session.commit(back.intentSender)
        }
    }

    private companion object {
        const val HOUR = 60 * 60 * 1000L
        const val DAY = 24 * HOUR
    }
}
