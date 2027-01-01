package aiditer.aid.engine

import android.app.Service
import android.content.Intent
import android.os.Debug
import android.os.ParcelFileDescriptor
import java.io.File
import java.net.InetSocketAddress
import java.net.Socket
import kotlin.system.exitProcess

/**
 * Runs the model. Android gives this process a user of its own without any permission (isolatedProcess in the manifest):
 * no internet, no files of the app, no keys. A harmful model file could take over only this. When nobody needs the
 * engine any more, the process ends, and with it everything it had in mind.
 */
class EngineService : Service() {
    private val turn = Any()

    private val engine = object : IEngine.Stub() {
        override fun load(kind: String, model: ParcelFileDescriptor, words: Int, threads: Int, threadsToRead: Int, repack: Boolean): String = synchronized(turn) {
            require(kind in KINDS)
            try {
                System.loadLibrary("engine$kind")
            } catch (_: UnsatisfiedLinkError) {
                model.close()
                return "engine"
            }
            Native.load(model.detachFd(), words, threads, threadsToRead, repack)
        }

        override fun thinks() = synchronized(turn) { Native.thinks() }

        override fun ask(roles: IntArray, texts: List<String>, think: Boolean, most: Int, heat: Float, heard: IHeard): String = synchronized(turn) {
            Native.ask(roles, Array(texts.size) { texts[it].toByteArray() }, think, most, heat, object : Native.Listener {
                override fun heard(thinking: ByteArray, text: ByteArray) = heard.heard(thinking, text)
            })
        }

        override fun measure(threads: Int, read: Int, write: Int) = synchronized(turn) { Native.measure(threads, read, write) }
        // Without waiting for its turn: it is for what runs now.
        override fun halt() = Native.halt()

        override fun memory(): LongArray = Debug.MemoryInfo().also { Debug.getMemoryInfo(it) }.let {
            longArrayOf(it.totalPss.toLong(), it.totalPrivateDirty.toLong() + it.getMemoryStat("summary.total-swap").toLong())
        }

        override fun reach(file: String): List<String> = buildList {
            add("user " + android.os.Process.myUid())
            if (runCatching { Socket().use { it.connect(InetSocketAddress("1.1.1.1", 443), 3000) } }.isSuccess) add("internet")
            if (runCatching { File(file).inputStream().use { it.read() } }.isSuccess) add("file")
            if (runCatching { java.security.KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.aliases() }.isSuccess) add("keys")
        }
    }

    override fun onBind(intent: Intent) = engine

    override fun onUnbind(intent: Intent?): Boolean {
        exitProcess(0)
    }

    private companion object {
        val KINDS = setOf("80", "82", "86", "x86")
    }
}
