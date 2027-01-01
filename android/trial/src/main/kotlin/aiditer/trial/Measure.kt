package aiditer.trial

import android.app.ActivityManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.ServiceConnection
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import aiditer.aid.engine.EngineService
import aiditer.aid.engine.IEngine
import aiditer.aid.engine.IHeard
import aiditer.aid.engine.Processor
import java.io.File
import java.util.Locale
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout

fun about(context: Context): String {
    val memory = ActivityManager.MemoryInfo().also { context.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
    val chip = if (Build.VERSION.SDK_INT >= 31) "${Build.SOC_MANUFACTURER} ${Build.SOC_MODEL}" else Build.HARDWARE
    return "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}\n$chip, ${Processor.cores} cores (${Processor.strong} strong), engine ${Processor.kind}\n" +
        "Memory: ${gb(memory.totalMem)} GB, free ${gb(memory.availMem)} GB"
}

private fun gb(bytes: Long) = f(bytes / 1073741824f)
private fun f(number: Float) = String.format(Locale.ROOT, "%.1f", number)

/** Battery in °C, and how close Android is to slowing the phone down (0 is not at all). */
private fun warmth(context: Context): String {
    val battery = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
    val power = context.getSystemService(PowerManager::class.java)
    return "${f((battery?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0) ?: 0) / 10f)} °C, ${battery?.getIntExtra(BatteryManager.EXTRA_LEVEL, 0)}% battery, heat step ${power.currentThermalStatus}"
}

/** The engine's process, which starts for this and ends after it. */
private suspend fun <T> withEngine(context: Context, use: suspend (IEngine) -> T): T {
    val there = CompletableDeferred<IEngine>()
    val gone = CompletableDeferred<Unit>()
    val link = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName, binder: IBinder) { there.complete(IEngine.Stub.asInterface(binder)) }
        override fun onServiceDisconnected(name: ComponentName) { gone.complete(Unit) }
    }
    check(context.bindService(Intent(context, EngineService::class.java), link, Context.BIND_AUTO_CREATE or Context.BIND_IMPORTANT))
    try {
        return use(withTimeout(20_000) { there.await() })
    } finally {
        context.unbindService(link)
        delay(1500)
    }
}

private suspend fun IEngine.open(file: File, threads: Int, repack: Boolean): Pair<String, Float> {
    val began = System.nanoTime()
    val word = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).use { load(Processor.kind, it, 4096, threads, threads, repack) }
    return word to (System.nanoTime() - began) / 1e9f
}

/** Everything about one model. `say` gets each line as soon as it is known. */
suspend fun measure(context: Context, file: File, minutes: Float, say: (String) -> Unit) = withContext(Dispatchers.IO) {
    var best = Processor.strong
    say(about(context)); say("Model: ${file.name}"); say("Before: ${warmth(context)}")
    // A file of the app that the engine must not be able to open.
    val secret = File(context.filesDir, "secret").apply { writeText("secret") }
    withEngine(context) { engine ->
        val reach = engine.reach(secret.path)
        say("Closed off: " + if (reach.size == 1) "yes, ${reach[0]}" else "NO, it reaches $reach")
        val (word, seconds) = engine.open(file, best, true)
        if (word.isNotEmpty()) { say("Did not load: $word"); return@withEngine }
        say("Loaded in ${f(seconds)} s, memory ${engine.memory().joinToString(" / ") { f(it / 1048576f) }} GB")
        val speeds = listOf(1, 2, 4, 6, 8).filter { it <= Processor.cores }.associateWith { engine.measure(it, 128, 24) }
        for ((threads, speed) in speeds) say("$threads threads: reads ${f(speed[0])}, writes ${f(speed[1])} tokens/s")
        best = speeds.maxBy { it.value[1] }.key
        val reads = speeds.maxBy { it.value[0] }.key
        say("Best: $best for writing, $reads for reading")
    }
    withEngine(context) { engine ->
        val (word, seconds) = engine.open(file, best, false)
        if (word.isNotEmpty()) { say("Did not load without repacking: $word"); return@withEngine }
        val speed = engine.measure(best, 128, 24)
        say("Without repacking: loaded in ${f(seconds)} s, reads ${f(speed[0])}, writes ${f(speed[1])}, memory ${engine.memory().joinToString(" / ") { f(it / 1048576f) }} GB")
    }
    withEngine(context) { engine ->
        val (word, _) = engine.open(file, best, true)
        if (word.isNotEmpty()) return@withEngine
        val said = mutableListOf("You are a helpful assistant. Answer briefly.", "What should I see in Lisbon in one day? Three short tips.")
        val roles = mutableListOf(0, 1)
        for (next in listOf("Which of them is best when it rains?", null)) {
            val answer = StringBuilder(); var thought = 0
            val end = engine.ask(roles.toIntArray(), said, false, 200, 0.7f, object : IHeard.Stub() {
                override fun heard(thinking: ByteArray, text: ByteArray) { synchronized(answer) { answer.append(String(text)); thought += thinking.size } }
            })
            delay(300)
            val text = synchronized(answer) { answer.toString().trim() }
            say("Question: ${said.last()}\nAnswer: $text\n($end${if (thought > 0) ", $thought bytes of thinking" else ""}; thinks: ${engine.thinks()})")
            if (next != null) { said += text; roles += 2; said += next; roles += 1 }
        }
        if (engine.thinks()) {
            var thought = 0; val answer = StringBuilder()
            val end = engine.ask(intArrayOf(1), listOf("What is 17 + 25?"), true, 400, 0.7f, object : IHeard.Stub() {
                override fun heard(thinking: ByteArray, text: ByteArray) { synchronized(answer) { thought += thinking.size; answer.append(String(text)) } }
            })
            delay(300); say("With thinking: $thought bytes thought, answer: ${synchronized(answer) { answer.toString().trim() }}\n($end)")
        }
        val until = System.nanoTime() + (minutes * 60e9).toLong(); val began = System.nanoTime()
        var round = 0
        while (System.nanoTime() < until) {
            val speed = engine.measure(best, 32, 64)
            if (round++ % 4 == 0) say("After ${(System.nanoTime() - began) / 1_000_000_000} s: writes ${f(speed[1])} tokens/s, ${warmth(context)}")
        }
        val memory = ActivityManager.MemoryInfo().also { context.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
        say("At the end: ${warmth(context)}, free memory ${gb(memory.availMem)} GB")
    }
    secret.delete()
    say("Finished")
}
