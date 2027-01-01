package aiditer.aid

import android.app.ActivityManager
import android.content.Context
import android.content.pm.PackageManager
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.GLES20
import android.os.Build
import android.os.StatFs
import android.text.format.Formatter
import androidx.annotation.StringRes
import java.io.File
import java.util.Locale

/** One line about this phone. */
class Fact(@StringRes val name: Int, val value: String)

/** Which models this phone could run. `biggest` is the size of the file in GB, or 0 if there is none. */
class Fit(val biggest: Float, val parameters: String, val slow: Boolean, val full: Boolean)

/** What matters for running models. Needs no permission, holds nothing that tells this phone from others of its kind. */
class Device(val phone: List<Fact>, val power: List<Fact>, val space: List<Fact>, val fit: Fit)

private const val GIB = 1024f * 1024 * 1024

/** Takes a moment, so not on the main thread. */
fun lookAt(context: Context): Device {
    val none = context.getString(R.string.unknown)
    val memory = ActivityManager.MemoryInfo().also { context.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
    val disk = StatFs(context.filesDir.path)
    val spoken = context.spoken()
    val size = { bytes: Long -> Formatter.formatShortFileSize(context, bytes) }
    val ram = { bytes: Long -> context.getString(R.string.gb, String.format(spoken, "%.1f", bytes / GIB)) }
    val about = runCatching { File("/proc/cpuinfo").readText() }.getOrDefault("")
    val speedups = speedups(about)
    val chip = if (Build.VERSION.SDK_INT >= 31 && Build.SOC_MODEL != Build.UNKNOWN) "${Build.SOC_MANUFACTURER} ${Build.SOC_MODEL}" else Build.HARDWARE
    val (graphics, ways) = graphics()
    val vulkan = context.packageManager.systemAvailableFeatures.firstOrNull { it.name == PackageManager.FEATURE_VULKAN_HARDWARE_VERSION }?.version
    return Device(
        listOf(
            Fact(R.string.brand, Build.MANUFACTURER.replaceFirstChar(Char::uppercase)),
            Fact(R.string.phone_model, Build.MODEL),
            Fact(R.string.android, "${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})"),
            Fact(R.string.patch, Build.VERSION.SECURITY_PATCH.ifEmpty { none }),
        ),
        listOf(
            Fact(R.string.chip, chip.ifBlank { none }),
            Fact(R.string.cores, cores(speeds(), Runtime.getRuntime().availableProcessors(), spoken)),
            Fact(R.string.kind, Build.SUPPORTED_ABIS.firstOrNull() ?: none),
            Fact(R.string.speedups, speedups.joinToString { context.getString(it) }.ifEmpty { context.getString(R.string.speedups_none) }),
            Fact(R.string.graphics, graphics.ifBlank { none }),
            Fact(R.string.graphics_ways, listOfNotNull(vulkan?.let { "Vulkan ${it shr 22}.${it shr 12 and 0x3ff}" }, ways.ifBlank { null }).joinToString().ifEmpty { none }),
        ),
        listOf(
            Fact(R.string.ram, ram(memory.totalMem)),
            Fact(R.string.ram_free, ram(memory.availMem)),
            Fact(R.string.storage, size(disk.totalBytes)),
            Fact(R.string.storage_free, size(disk.availableBytes)),
        ),
        fit(memory.totalMem, disk.availableBytes, R.string.dot in speedups),
    )
}

/** Android and other apps need most of the memory, so about a third is for a model, and what it keeps in mind comes on top. */
internal fun fit(memory: Long, storage: Long, fast: Boolean): Fit {
    val total = memory / GIB
    // The file of a model, with numbers of four bits. In steps of half a GB, because it's only an estimate.
    val biggest = if (total < 3) 0f else ((total * 0.35f * 2).toInt() / 2f).coerceIn(1f, 8f)
    val parameters = when {
        biggest < 2 -> "1"
        biggest < 3 -> "3"
        biggest < 5 -> "4"
        else -> "8"
    }
    return Fit(biggest, parameters, !fast, storage < (biggest + 1) * GIB)
}

/** Instructions that make models several times faster. */
internal fun speedups(about: String): List<Int> {
    val words = about.lineSequence().firstOrNull { it.startsWith("Features") }.orEmpty().split(' ', '\t')
    return listOf("asimddp" to R.string.dot, "i8mm" to R.string.matrix).filter { it.first in words }.map { it.second }
}

/** The highest speed of each core in kHz. Some phones don't tell. */
private fun speeds(): List<Long> = File("/sys/devices/system/cpu").listFiles { file -> file.name.matches(Regex("cpu[0-9]+")) }.orEmpty()
    .mapNotNull { runCatching { File(it, "cpufreq/cpuinfo_max_freq").readText().trim().toLong() }.getOrNull() }

/** Such as "8 (1 × 3.3 GHz, 7 × 2.2 GHz)". */
internal fun cores(speeds: List<Long>, all: Int, spoken: Locale): String {
    // Below 100 MHz it is no real answer.
    if (speeds.size != all || speeds.any { it < 100_000 }) return "$all"
    val groups = speeds.groupingBy { it }.eachCount().toSortedMap(reverseOrder())
    return groups.entries.joinToString(", ", "$all (", ")") { (speed, count) -> String.format(spoken, "%d × %.1f GHz", count, speed / 1e6) }
}

/** Name of the graphics chip and its version of OpenGL. Only drawing tells, so this draws on nothing for a moment. */
private fun graphics(): Pair<String, String> = runCatching {
    val display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
    EGL14.eglInitialize(display, IntArray(1), 0, IntArray(1), 0)
    val found = arrayOfNulls<EGLConfig>(1)
    EGL14.eglChooseConfig(display, intArrayOf(EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGL14.EGL_SURFACE_TYPE, EGL14.EGL_PBUFFER_BIT, EGL14.EGL_NONE), 0, found, 0, 1, IntArray(1), 0)
    val context = EGL14.eglCreateContext(display, found[0], EGL14.EGL_NO_CONTEXT, intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE), 0)
    val surface = EGL14.eglCreatePbufferSurface(display, found[0], intArrayOf(EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE), 0)
    try {
        EGL14.eglMakeCurrent(display, surface, surface, context)
        val version = GLES20.glGetString(GLES20.GL_VERSION).orEmpty()
        GLES20.glGetString(GLES20.GL_RENDERER).orEmpty() to Regex("OpenGL ES [0-9.]+").find(version)?.value.orEmpty()
    } finally {
        // The display itself also belongs to the screen, so it stays.
        EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
        EGL14.eglDestroySurface(display, surface)
        EGL14.eglDestroyContext(display, context)
        EGL14.eglReleaseThread()
    }
}.getOrDefault("" to "")
