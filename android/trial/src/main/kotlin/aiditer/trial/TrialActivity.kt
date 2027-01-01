package aiditer.trial

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private class Sample(val title: String, val repo: String, val version: String, val file: String, val bytes: Long, val sum: String)

private val samples = listOf(
    Sample("Qwen 3.5 0.8B", "Qwen3.5-0.8B-GGUF", "6ab461498e2023f6e3c1baea90a8f0fe38ab64d0", "Qwen3.5-0.8B-Q4_0.gguf", 507154688, "444406ddd926550c724ec18d5120a9d40ded44908a063b0e66e9a7e5464c652c"),
    Sample("Qwen 3.5 2B", "Qwen3.5-2B-GGUF", "f6d5376be1edb4d416d56da11e5397a961aca8ae", "Qwen3.5-2B-Q4_0.gguf", 1214873856, "cd70221bebaee0503e0f6717e174250cd7825aa88438b3aabec9ad55731d9bb1"),
    Sample("Qwen 3.5 4B", "Qwen3.5-4B-GGUF", "e87f176479d0855a907a41277aca2f8ee7a09523", "Qwen3.5-4B-Q4_0.gguf", 2583221408, "298fcb5fe7a77ccc79745ae24751560c5ac56874caff4bb39b1f2055bd72b8bb"),
    Sample("Gemma 4 E2B", "gemma-4-E2B-it-GGUF", "0314792d7f1f7e229411f620751375812bb9faf2", "gemma-4-E2B-it-Q4_0.gguf", 3041378400, "31d3a3c630d4e71a7416498c42660dd3805066948acaec76a47e1ffac7010132"),
)

class TrialActivity : ComponentActivity() {
    private val lines = mutableStateListOf<String>()
    private var busy by mutableStateOf("")
    private var part by mutableFloatStateOf(0f)
    private var there by mutableStateOf(setOf<String>())

    private fun place(one: Sample) = File(filesDir, one.file)
    private fun look() { there = samples.filter { place(it).exists() }.map { it.file }.toSet() }

    override fun onCreate(before: Bundle?) {
        super.onCreate(before)
        enableEdgeToEdge(SystemBarStyle.dark(0), SystemBarStyle.dark(0))
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        look()
        lines += about(this)
        setContent {
            MaterialTheme(darkColorScheme(primary = Color(0xFFE2C98F), onPrimary = Color(0xFF261C05), background = Color(0xFF0A110E), surface = Color(0xFF0A110E), surfaceContainerHighest = Color(0xFF192620))) { Page() }
        }
    }

    @androidx.compose.runtime.Composable
    private fun Page() = Scaffold { bars ->
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bars).padding(16.dp), Arrangement.spacedBy(12.dp)) {
            Text("Model Test", style = MaterialTheme.typography.headlineMedium)
            Text("Downloads a model and measures it, in about 5 minutes. Keep this app open and the phone unplugged meanwhile. Nothing is sent anywhere: copy the report at the end.", style = MaterialTheme.typography.bodyMedium)
            if (busy.isNotEmpty()) {
                Text(busy, color = MaterialTheme.colorScheme.primary)
                if (part > 0) LinearProgressIndicator({ part }, Modifier.fillMaxWidth()) else LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            for (one in samples) Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp), Arrangement.spacedBy(8.dp)) {
                    Text("${one.title} · ${String.format(java.util.Locale.ROOT, "%.1f", one.bytes / 1e9)} GB", style = MaterialTheme.typography.titleMedium)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (one.file in there) {
                            Button({ start(one) }, enabled = busy.isEmpty()) { Text("Measure") }
                            OutlinedButton({ place(one).delete(); look() }, enabled = busy.isEmpty()) { Text("Delete") }
                        } else Button({ fetch(one) }, enabled = busy.isEmpty()) { Text("Download") }
                    }
                }
            }
            if (lines.size > 1) Button({ getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("report", lines.joinToString("\n"))) }, enabled = busy.isEmpty()) { Text("Copy Report") }
            SelectionContainer { Text(lines.joinToString("\n"), style = MaterialTheme.typography.bodySmall) }
        }
    }

    private fun work(title: String, what: suspend () -> Unit) {
        busy = title; part = 0f
        lifecycleScope.launch {
            try { what() } catch (e: Exception) { if (isDestroyed) throw e; lines += "Broke off: ${e.javaClass.simpleName} ${e.message}" } finally { busy = ""; part = 0f; look() }
        }
    }

    private fun start(one: Sample) = work("Measuring ${one.title}…") {
        lines.clear()
        measure(this, place(one), intent.getFloatExtra("minutes", 3f)) { line -> runOnUiThread { lines += line }; android.util.Log.i("trial", line) }
    }

    private fun fetch(one: Sample) = work("Downloading ${one.title}…") {
        withContext(Dispatchers.IO) {
            val half = File(filesDir, one.file + ".part")
            if (half.length() < one.bytes) {
                val link = URL("https://huggingface.co/unsloth/${one.repo}/resolve/${one.version}/${one.file}").openConnection() as HttpURLConnection
                link.connectTimeout = 20_000; link.readTimeout = 30_000
                if (half.length() > 0) link.setRequestProperty("Range", "bytes=${half.length()}-")
                check(link.responseCode in 200..206) { "answer ${link.responseCode}" }
                FileOutputStream(half, link.responseCode == 206).use { to ->
                    link.inputStream.use { from ->
                        val piece = ByteArray(1 shl 18); var all = if (link.responseCode == 206) half.length() else 0L
                        while (true) { ensureActive(); val n = from.read(piece); if (n < 0) break; to.write(piece, 0, n); all += n; part = all.toFloat() / one.bytes }
                    }
                }
            }
            runOnUiThread { busy = "Checking ${one.title}…"; part = 0f }
            val sum = MessageDigest.getInstance("SHA-256")
            half.inputStream().use { from -> val piece = ByteArray(1 shl 20); while (true) { val n = from.read(piece); if (n < 0) break; sum.update(piece, 0, n) } }
            if (sum.digest().joinToString("") { "%02x".format(it) } != one.sum) { half.delete(); error("the file is not what it should be; it was deleted") }
            check(half.renameTo(place(one)))
        }
    }
}
