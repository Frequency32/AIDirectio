package aiditer.aid

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.graphics.shapes.RoundedPolygon
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.flow.first

private const val LOCAL = "android.permission.ACCESS_LOCAL_NETWORK"

@Composable
fun Screens(brain: Brain, unlock: () -> Unit, prove: (() -> Unit) -> Unit) {
    val motion = MaterialTheme.motionScheme
    AnimatedContent(
        brain.step, label = "step",
        transitionSpec = { (fadeIn(motion.defaultEffectsSpec()) + scaleIn(motion.defaultSpatialSpec(), 0.94f)) togetherWith fadeOut(motion.fastEffectsSpec()) },
    ) { step ->
        when (step) {
            Step.Chat -> Chat(brain)
            Step.Choose -> Choose(brain)
            Step.SetPhone -> SetPhone(brain)
            Step.SetSource -> SetSource(brain)
            Step.SetList -> SetList(brain)
            Step.SetHub -> HubPage(brain, { brain.setUp(Step.SetSource) }, 2)
            Step.SetDone -> SetDone(brain)
            Step.Settings -> SettingsPage(brain)
            Step.Models -> ModelsPage(brain)
            Step.Hub -> HubPage(brain, { brain.go(Step.Models) })
            Step.Looks -> LooksPage(brain)
            Step.Privacy -> PrivacyPage(brain, prove)
            Step.System -> SystemPage(brain)
            Step.Licenses -> LicensesPage(brain)
            Step.Device -> DevicePage(brain)
            Step.NoLock -> NoLock()
            Step.Locked -> {
                // Asks at once, but not before the app is in front: Android would drop the question. The button is for a second try.
                val life = LocalLifecycleOwner.current.lifecycle
                LaunchedEffect(Unit) { life.currentStateFlow.first { it == Lifecycle.State.RESUMED }; unlock() }
                Page(R.drawable.lock, MaterialShapes.Cookie9Sided, R.string.locked, R.string.locked_text) { Main(R.string.unlock, unlock) }
            }
            Step.Starting -> Wait(R.string.starting, R.string.starting_text)
            Step.Opening -> Wait(R.string.opening, R.string.opening_text)
            Step.SignIn -> SignIn(brain)
            Step.Approval -> Page(R.drawable.shield, MaterialShapes.Clover4Leaf, R.string.approval, R.string.approval_text)
            Step.Nearby -> Nearby(brain::nearbyAsked)
            Step.Scan -> Scan(brain)
            Step.Number -> Page(R.drawable.shield, MaterialShapes.Sunny, R.string.number, R.string.number_text) { Number(brain.number) }
            Step.Trouble -> {
                val (title, text) = words(brain.trouble)
                Page(R.drawable.info, MaterialShapes.SoftBurst, title, text, calm = false) {
                    Main(R.string.again, brain::again)
                    Second(R.string.settings) { brain.go(Step.Settings) }
                    Other(brain)
                    NewVersion(brain.news)
                }
            }
        }
    }
}

/** One thought per screen: a shape, a title, a sentence, and what to do. */
@Composable
private fun Page(@DrawableRes icon: Int?, shape: RoundedPolygon, @StringRes title: Int, @StringRes text: Int, calm: Boolean = true, @StringRes under: Int? = null, content: @Composable ColumnScope.() -> Unit = {}) {
    Frame(content) {
        Plaque(shape, 168.dp, calm) { color -> if (icon == null) Gate(104.dp, color) else Icon(painterResource(icon), null, Modifier.size(64.dp), color) }
        Spacer(Modifier.height(36.dp))
        Words(title, text, under)
    }
}

/** A lacquered shape with what matters on it. It turns into place when it appears; without `calm` it is amber. */
@Composable
internal fun Plaque(shape: RoundedPolygon, size: Dp, calm: Boolean = true, content: @Composable (Color) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val back = if (calm) colors.primaryContainer else LocalSigns.current.lookWash
    val front = if (calm) colors.onPrimaryContainer else LocalSigns.current.look
    var there by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { there = true }
    val turn by animateFloatAsState(if (there) 0f else -70f, MaterialTheme.motionScheme.slowSpatialSpec(), label = "turn")
    Box(Modifier.size(size), Alignment.Center) {
        val outline = shape.toShape()
        Box(
            Modifier.fillMaxSize().graphicsLayer { rotationZ = turn }.clip(outline)
                .background(Brush.verticalGradient(listOf(lerp(back, front, 0.10f), back))).border(1.dp, front.copy(alpha = 0.35f), outline),
        )
        content(front)
    }
}

@Composable
internal fun Frame(actions: @Composable ColumnScope.() -> Unit = {}, content: @Composable ColumnScope.() -> Unit) = Scaffold { bars ->
    // Lamplight from above.
    val light = MaterialTheme.colorScheme.secondary.copy(alpha = 0.12f)
    BoxWithConstraints(Modifier.fillMaxSize().drawBehind { drawRect(Brush.radialGradient(listOf(light, Color.Transparent), Offset(size.width / 2, 0f), size.width)) }.padding(bars), Alignment.TopCenter) {
        // What it says is in the middle, and what to do is at the bottom, near the thumb.
        Column(
            Modifier.widthIn(max = 520.dp).verticalScroll(rememberScrollState()).heightIn(min = maxHeight).padding(24.dp),
            Arrangement.SpaceBetween, Alignment.CenterHorizontally,
        ) {
            Spacer(Modifier)
            Column(horizontalAlignment = Alignment.CenterHorizontally, content = content)
            Column(horizontalAlignment = Alignment.CenterHorizontally, content = actions)
        }
    }
}

@Composable
internal fun Words(@StringRes title: Int, @StringRes text: Int, @StringRes under: Int? = null) {
    Text(stringResource(title), Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmallEmphasized, textAlign = TextAlign.Center)
    if (under != null) Text(stringResource(under), Modifier.padding(top = 4.dp), MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
    Spacer(Modifier.height(16.dp))
    Text(stringResource(text), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge, textAlign = TextAlign.Center)
    Spacer(Modifier.height(32.dp))
}

@Composable
internal fun Main(@StringRes text: Int, action: () -> Unit) {
    val height = ButtonDefaults.MediumContainerHeight
    Button(action, shapes = ButtonDefaults.shapesFor(height), modifier = Modifier.fillMaxWidth().heightIn(height), contentPadding = ButtonDefaults.contentPaddingFor(height)) {
        Text(stringResource(text), style = ButtonDefaults.textStyleFor(height))
    }
}

@Composable
internal fun Second(@StringRes text: Int, action: () -> Unit) = TextButton(action, shapes = ButtonDefaults.shapes(), modifier = Modifier.padding(top = 8.dp).heightIn(48.dp)) { Text(stringResource(text)) }

@Composable
internal fun Wait(@StringRes title: Int, @StringRes text: Int) = Frame {
    LoadingIndicator(Modifier.size(144.dp))
    Spacer(Modifier.height(32.dp))
    Words(title, text)
}

@Composable
private fun NoLock() {
    val context = LocalContext.current
    Page(R.drawable.lock, MaterialShapes.Cookie9Sided, R.string.no_lock, R.string.no_lock_text) {
        Main(R.string.open_settings) { runCatching { context.startActivity(Intent(Settings.ACTION_SECURITY_SETTINGS)) } }
        LanguageButton()
    }
}

@Composable
private fun SignIn(brain: Brain) {
    val context = LocalContext.current
    var problem by remember { mutableStateOf(false) }
    Page(R.drawable.shield, MaterialShapes.Clover4Leaf, R.string.sign_in, if (problem) R.string.no_browser else R.string.sign_in_text) {
        // The Go side has checked that this is Tailscale's own site.
        Main(R.string.open_page) { problem = runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(brain.page)).addCategory(Intent.CATEGORY_BROWSABLE)) }.isFailure }
        Other(brain)
    }
}

/** Since Android 17, talking to devices in the same Wi-Fi needs the user's word. Without it, there is a way around. */
@Composable
private fun Nearby(done: () -> Unit) {
    val context = LocalContext.current
    val needed = Build.VERSION.SDK_INT >= 37 && context.checkSelfPermission(LOCAL) != PackageManager.PERMISSION_GRANTED
    if (!needed) return LaunchedEffect(Unit) { done() }
    val ask = rememberLauncherForActivityResult(RequestPermission()) { done() }
    Page(null, MaterialShapes.Cookie4Sided, R.string.nearby, R.string.nearby_text) {
        Main(R.string.go_on) { ask.launch(LOCAL) }
        Second(R.string.not_now, done)
    }
}

@Composable
private fun Scan(brain: Brain) {
    val context = LocalContext.current
    var allowed by remember { mutableStateOf(context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) }
    var refused by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(RequestPermission()) { allowed = it; refused = !it }
    if (!allowed) return Page(R.drawable.code, MaterialShapes.Cookie4Sided, R.string.scan, if (refused) R.string.camera_text else R.string.scan_text) {
        Main(if (refused) R.string.open_settings else R.string.open_camera) {
            if (refused) context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
            else ask.launch(Manifest.permission.CAMERA)
        }
        Other(brain)
    }
    Frame({ Other(brain) }) {
        Scanner(Modifier.fillMaxWidth().aspectRatio(1f).clip(MaterialTheme.shapes.extraLargeIncreased).background(Color.Black), brain::scanned)
        Spacer(Modifier.height(32.dp))
        Words(R.string.scan, R.string.scan_text)
    }
}

@Composable
private fun Number(number: String) = Surface(color = MaterialTheme.colorScheme.primaryContainer, shape = MaterialTheme.shapes.extraLargeIncreased) {
    Row(Modifier.padding(horizontal = 32.dp, vertical = 20.dp).semantics { liveRegion = LiveRegionMode.Polite }, Arrangement.Center) {
        Text("${number.take(3)} ${number.drop(3)}", style = MaterialTheme.typography.displayMedium)
    }
}

/** The way out of connecting to home. */
@Composable
private fun Other(brain: Brain) {
    BackHandler { brain.choose("") }
    Second(R.string.other_way) { brain.choose("") }
}

/** Title and text for a word from the gateway or this app. */
internal fun words(word: String): Pair<Int, Int> = when (word) {
    "code-over" -> R.string.code_over to R.string.code_over_text
    "code-used" -> R.string.code_used to R.string.code_used_text
    "other-code" -> R.string.other_code to R.string.other_code_text
    "refused" -> R.string.refused to R.string.refused_text
    "not-paired" -> R.string.not_paired to R.string.not_paired_text
    "chat-busy" -> R.string.busy to R.string.busy_text
    "message-too-long" -> R.string.too_long to R.string.too_long_text
    "answer-broke" -> R.string.broke to R.string.broke_text
    "engine-away" -> R.string.engine_away to R.string.engine_away_text
    "model-not-starting" -> R.string.not_starting to R.string.not_starting_text
    "must-save" -> R.string.must_save to R.string.must_save_text
    "phone-memory" -> R.string.phone_memory to R.string.phone_memory_text
    "phone-full" -> R.string.phone_full to R.string.phone_full_text
    "model-offline" -> R.string.model_offline to R.string.model_offline_text
    "model-gone" -> R.string.model_gone to R.string.model_gone_text
    "model-not-genuine" -> R.string.model_not_genuine to R.string.model_not_genuine_text
    "model-too-big" -> R.string.model_too_big to R.string.model_too_big_text
    "needs-token" -> R.string.needs_token to R.string.needs_token_text
    "no-access" -> R.string.no_access to R.string.no_access_text
    "needs-wifi" -> R.string.needs_wifi to R.string.needs_wifi_text
    "file-unreadable" -> R.string.file_unreadable to R.string.file_unreadable_text
    "file-no-model" -> R.string.file_no_model to R.string.file_no_model_text
    "chat-gone" -> R.string.gone to R.string.gone_text
    "chat-unreadable" -> R.string.unreadable to R.string.unreadable_text
    "chat-disk" -> R.string.disk to R.string.disk_text
    "update-offline" -> R.string.update_offline to R.string.update_offline_text
    "not-genuine" -> R.string.not_genuine to R.string.not_genuine_text
    "no-newer" -> R.string.no_newer to R.string.no_newer_text
    "update-failed" -> R.string.update_failed to R.string.update_failed_text
    "no-model" -> R.string.no_model to R.string.no_model_text
    "old-home" -> R.string.old_home to R.string.old_home_text
    "old-app" -> R.string.old_app to R.string.old_app_text
    "no-tailscale" -> R.string.no_tailscale to R.string.no_tailscale_text
    "away" -> R.string.away to R.string.away_text
    else -> R.string.failed to R.string.failed_text
}
