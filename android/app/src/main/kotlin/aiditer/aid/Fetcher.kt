package aiditer.aid

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Says that a model is being downloaded, so that Android lets it go on when the app isn't on the screen. */
class Fetcher : Service() {
    private val scope = MainScope()
    private var follows = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, start: Int): Int {
        Library.begin(this)
        val spoken = spokenContext()
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(CHANNEL, spoken.getString(R.string.downloads), NotificationManager.IMPORTANCE_LOW))
        startForeground(1, about(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        if (!follows) {
            follows = true
            scope.launch {
                while (Library.loads.values.any { it.runs }) {
                    getSystemService(NotificationManager::class.java).notify(1, about())
                    delay(1000)
                }
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
            }
        }
        return START_NOT_STICKY
    }

    private fun spokenContext() = pinned(this)?.let(::createConfigurationContext) ?: this

    private fun about(): Notification {
        val spoken = spokenContext()
        val load = Library.loads.values.firstOrNull { it.state == "loading" || it.state == "checking" } ?: Library.loads.values.firstOrNull { it.runs }
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL).setSmallIcon(R.drawable.icon_mono).setContentIntent(open).setOngoing(true).setOnlyAlertOnce(true)
            .setContentTitle(load?.title ?: spoken.getString(R.string.app_name)).setContentText(spoken.getString(if (load?.state == "checking") R.string.load_checking else R.string.load_now))
            .setProgress(100, ((load?.part ?: 0f) * 100).toInt(), load == null || load.state != "loading").build()
    }

    /** Android gives each app only some hours a day for this. Then it goes on when the app is opened again. */
    override fun onTimeout(start: Int, type: Int) {
        Library.loads.filterValues { it.runs }.keys.toList().forEach(Library::pause)
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() = scope.cancel()

    private companion object { const val CHANNEL = "downloads" }
}
