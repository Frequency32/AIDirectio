package aiditer.aid.engine

import android.os.Build
import java.io.File

/** What matters about the processor. */
object Processor {
    private val words by lazy { runCatching { File("/proc/cpuinfo").readText() }.getOrDefault("").lineSequence().firstOrNull { it.startsWith("Features") }.orEmpty().split(' ', '\t') }

    /** The fastest engine that it understands. */
    val kind: String get() = when {
        Build.SUPPORTED_ABIS.first() == "x86_64" -> "x86"
        "i8mm" in words && "asimddp" in words && "asimdhp" in words -> "86"
        "asimddp" in words && "asimdhp" in words -> "82"
        else -> "80"
    }

    val cores = Runtime.getRuntime().availableProcessors()

    private val speeds by lazy { (0 until cores).mapNotNull { runCatching { File("/sys/devices/system/cpu/cpu$it/cpufreq/cpuinfo_max_freq").readText().trim().toLong() }.getOrNull() } }

    /** Cores that aren't made for saving power. So many read the question fastest. */
    val strong: Int get() = strong(speeds, cores)
    /** The fastest cores. So many write fastest: each token waits for the slowest one. */
    val quick: Int get() = quick(speeds, cores)
}

internal fun strong(speeds: List<Long>, cores: Int): Int = if (speeds.size != cores) (cores / 2).coerceAtLeast(1) else speeds.count { it >= speeds.max() * 0.7 }.coerceIn(minOf(2, cores), 6)
internal fun quick(speeds: List<Long>, cores: Int): Int = if (speeds.size != cores) minOf(2, cores) else speeds.count { it == speeds.max() }.coerceIn(minOf(2, cores), 4)
