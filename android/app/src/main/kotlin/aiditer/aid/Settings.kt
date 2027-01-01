package aiditer.aid

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.rememberTopAppBarState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.text.NumberFormat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private const val PROJECT = "https://github.com/Frequency32/AIDirectio"

/** The settings: a page for each thing. */
@Composable
fun SettingsPage(brain: Brain) = Sheet(R.string.settings, { brain.go(null) }) {
    Plain {
        if (brain.where.isNotEmpty()) Entry(R.string.models, stringResource(R.string.models_text), R.drawable.box, { Next() }) { brain.go(Step.Models) }
        Entry(R.string.appearance, stringResource(R.string.appearance_text), R.drawable.paint, { Next() }) { brain.go(Step.Looks) }
        Entry(R.string.privacy, stringResource(R.string.privacy_text), R.drawable.shield, { Next() }) { brain.go(Step.Privacy) }
        Entry(R.string.device, stringResource(R.string.device_text), R.drawable.phone, { Next() }) { brain.go(Step.Device) }
        Entry(R.string.system, stringResource(R.string.system_text), R.drawable.turn, { Next() }) { brain.go(Step.System) }
    }
    if (brain.where.isNotEmpty()) Group(R.string.runs) { Places(brain) }
}

/** Where the AI runs, to choose from. */
@Composable
internal fun Places(brain: Brain, chosen: () -> Unit = {}) {
    val mark: @Composable () -> Unit = { Icon(painterResource(R.drawable.check), stringResource(R.string.chosen), tint = MaterialTheme.colorScheme.secondary) }
    Entry(R.string.on_phone, stringResource(R.string.on_phone_text), R.drawable.phone, { if (brain.onPhone) mark() }) { chosen(); brain.choose("phone") }
    Entry(R.string.at_home, stringResource(R.string.at_home_text), R.drawable.home, { if (!brain.onPhone) mark() }) { chosen(); brain.choose("home") }
}

@Composable
internal fun Next() = Icon(painterResource(R.drawable.next), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)

@Composable
internal fun Plain(content: @Composable ColumnScope.() -> Unit) = Surface(Modifier.fillMaxWidth(), MaterialTheme.shapes.extraLarge, MaterialTheme.colorScheme.surfaceContainerHigh) { Column(Modifier.padding(vertical = 8.dp), content = content) }

@Composable
fun LooksPage(brain: Brain) = Sheet(R.string.appearance, { brain.go(Step.Settings) }) {
    var speaking by remember { mutableStateOf(false) }
    Plain {
        Column(Modifier.padding(16.dp, 12.dp), Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.theme), style = MaterialTheme.typography.titleMedium)
            val themes = listOf("" to R.string.theme_system, "light" to R.string.theme_light, "dark" to R.string.theme_dark)
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                themes.forEachIndexed { place, (name, title) ->
                    SegmentedButton(brain.theme == name, { brain.useTheme(name) }, SegmentedButtonDefaults.itemShape(place, themes.size)) { Text(stringResource(title), textAlign = TextAlign.Center) }
                }
            }
        }
        Entry(R.string.language, languageNow(), R.drawable.language) { speaking = true }
        if (hasWallpaperColors) Choice(R.string.wallpaper, R.string.wallpaper_text, brain.wallpaper, change = brain::useWallpaper)
    }
    if (speaking) LanguageSheet { speaking = false }
}

/** `prove` asks who is there, and then does something. Whatever protects less than before needs it. */
@Composable
fun PrivacyPage(brain: Brain, prove: (() -> Unit) -> Unit) = Sheet(R.string.privacy, { brain.go(Step.Settings) }) {
    var sure by remember { mutableStateOf(false) }
    var choosing by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    Group(R.string.opening_app) {
        Choice(R.string.pictures, R.string.pictures_text, brain.pictures) { yes -> if (yes) prove { brain.allowPictures(true) } else brain.allowPictures(false) }
        val about = when {
            brain.changing -> R.string.verify_changing
            else -> R.string.verify_text
        }
        Choice(R.string.verify, about, brain.verify, !brain.changing) { yes -> if (yes) prove { brain.askWho(true) } else sure = true }
        if (brain.unchanged.isNotEmpty()) {
            val (title, text) = words(brain.unchanged)
            Said(joined(stringResource(R.string.tag), stringResource(title), stringResource(text), stringResource(if (brain.unchanged in Home.UNSURE) R.string.verify_unsure else R.string.verify_not_changed)))
        }
        if (brain.verify) Entry(R.string.ask_after, stringResource(R.string.ask_after_text), end = { Text(stringResource(after(brain.rest)), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge) }) { choosing = true }
    }
    Group(R.string.chats) {
        Choice(R.string.secret_first, R.string.secret_first_text, brain.secretFirst, change = brain::beSecretFirst)
        Entry(R.string.delete_all, stringResource(R.string.delete_all_text), R.drawable.bin) { deleting = true }
    }
    if (sure) AlertDialog(
        { sure = false },
        confirmButton = { Button({ sure = false; prove { brain.askWho(false) } }, shapes = ButtonDefaults.shapes(), colors = ButtonDefaults.buttonColors(MaterialTheme.colorScheme.error, MaterialTheme.colorScheme.onError)) { Text(stringResource(R.string.verify_off)) } },
        dismissButton = { TextButton({ sure = false }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.cancel)) } },
        title = { Text(stringResource(R.string.verify_off_title)) }, text = { Text(stringResource(R.string.verify_off_text)) },
    )
    if (deleting) AlertDialog(
        { deleting = false },
        confirmButton = { Button({ deleting = false; brain.deleteAll() }, shapes = ButtonDefaults.shapes(), colors = ButtonDefaults.buttonColors(MaterialTheme.colorScheme.error, MaterialTheme.colorScheme.onError)) { Text(stringResource(R.string.delete)) } },
        dismissButton = { TextButton({ deleting = false }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.keep)) } },
        title = { Text(stringResource(R.string.delete_all_title)) }, text = { Text(stringResource(R.string.delete_all_sure)) },
    )
    if (choosing) AlertDialog(
        { choosing = false },
        confirmButton = { TextButton({ choosing = false }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.cancel)) } },
        title = { Text(stringResource(R.string.ask_after)) },
        text = {
            Column(Modifier.selectableGroup().verticalScroll(rememberScrollState())) {
                for (seconds in Brain.RESTS) Row(
                    Modifier.fillMaxWidth().heightIn(56.dp).selectable(brain.rest == seconds, role = Role.RadioButton) {
                        choosing = false
                        if (seconds > brain.rest) prove { brain.askAfter(seconds) } else brain.askAfter(seconds)
                    },
                    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
                ) {
                    RadioButton(brain.rest == seconds, null)
                    Column {
                        Text(stringResource(after(seconds)), color = MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.bodyLarge)
                        if (seconds == 0) Text(stringResource(R.string.after_now_text), style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        },
    )
}

@Composable
fun SystemPage(brain: Brain) = Sheet(R.string.system, { brain.go(Step.Settings) }) {
    val context = LocalContext.current
    fun browse(page: String) = runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page)).addCategory(Intent.CATEGORY_BROWSABLE)) }
    Plain {
        val news = brain.news
        Choice(R.string.news, R.string.news_text, news.on, change = news::use)
        val said = when (news.asked) {
            "asking" -> R.string.checking
            "current" -> R.string.check_current
            "offline" -> R.string.check_offline
            else -> null
        }
        Column(Modifier.padding(16.dp, 12.dp), Arrangement.spacedBy(8.dp)) {
            FilledTonalButton(news::check, Modifier.fillMaxWidth().heightIn(48.dp), enabled = news.asked != "asking" && news.progress == null) { Text(stringResource(R.string.check)) }
            if (said != null) Text(stringResource(said), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
        NewVersion(news)
        Row(Modifier.fillMaxWidth().heightIn(56.dp).padding(16.dp, 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Text(stringResource(R.string.version), style = MaterialTheme.typography.titleMedium)
            Text(BuildConfig.VERSION_NAME, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Entry(R.string.project, stringResource(R.string.project_text)) { browse(PROJECT) }
        Entry(R.string.wiki, stringResource(R.string.wiki_text)) { browse("$PROJECT/wiki") }
        Entry(R.string.licenses, stringResource(R.string.licenses_text)) { brain.go(Step.Licenses) }
    }
}

/** The lines of a licence are made for wide screens, so a paragraph becomes one line. Points, copyrights and names stay. */
private val broken = Regex("(?<=\\S)[ \t]*\n[ \t]*(?![ \t]*([-*•=]|\\(?\\w{1,3}[.)] |Copyright|©))")
private fun flowing(part: String) = if (part.startsWith("====")) part else part.replace(broken, " ")

/** The licences of all parts made by others. Thousands of lines, so only what is on the screen is drawn. */
@Composable
fun LicensesPage(brain: Brain) {
    val assets = LocalContext.current.assets
    val parts by produceState(emptyList<String>()) { value = withContext(Dispatchers.IO) { assets.open("licenses/All.txt").bufferedReader().use { it.readText() }.split(Regex("\n{2,}")).filter(String::isNotBlank).map(::flowing) } }
    BackHandler { brain.go(Step.System) }
    Scaffold(topBar = {
        TopAppBar(
            title = { Text(stringResource(R.string.licenses), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMediumEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = { IconButton({ brain.go(Step.System) }, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.back), stringResource(R.string.back)) } },
        )
    }) { bars ->
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp, bars.calculateTopPadding(), 16.dp, bars.calculateBottomPadding() + 16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            items(parts) { part ->
                // A line of signs, and below it the names of the parts.
                val names = part.startsWith("====")
                Text(
                    if (names) part.substringAfter('\n') else part, Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(top = if (names) 32.dp else 8.dp),
                    if (names) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant, style = if (names) MaterialTheme.typography.titleSmall else MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

private fun after(seconds: Int): Int = when (seconds) {
    0 -> R.string.after_now
    300 -> R.string.after_5
    900 -> R.string.after_15
    else -> R.string.after_1
}

@Composable
fun DevicePage(brain: Brain) = Sheet(R.string.device, { brain.go(Step.Settings) }) { Facts(true) }

/** What this phone has, and which models it can run. */
@Composable
internal fun Facts(report: Boolean) {
    val context = LocalContext.current
    var device by remember { mutableStateOf<Device?>(null) }
    var copied by remember { mutableStateOf(false) }
    val tag = stringResource(R.string.tag)
    LaunchedEffect(tag) { device = withContext(Dispatchers.Default) { lookAt(context) } }
    val now = device
    if (now == null) {
        Row(Modifier.padding(16.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { LoadingIndicator(); Text(stringResource(R.string.looking)) }
        return
    }
    val fit = now.fit
    val title = stringResource(if (fit.biggest == 0f) R.string.fit_none else R.string.fit_some)
    val text = listOfNotNull(
        if (fit.biggest == 0f) stringResource(R.string.fit_none_text) else stringResource(R.string.fit_some_text, NumberFormat.getInstance(context.spoken()).format(fit.biggest), fit.parameters),
        if (fit.biggest > 0 && fit.slow) stringResource(R.string.fit_slow) else null,
        if (fit.biggest > 0 && fit.full) stringResource(R.string.fit_storage) else null,
        stringResource(R.string.fit_estimate),
    ).joinToString(if (tag.startsWith("zh")) "" else " ")
    Surface(Modifier.fillMaxWidth(), MaterialTheme.shapes.extraLarge, MaterialTheme.colorScheme.primaryContainer) {
        Column(Modifier.padding(24.dp), Arrangement.spacedBy(8.dp)) {
            Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall)
            Text(text, style = MaterialTheme.typography.bodyLarge)
        }
    }
    val groups = listOf(R.string.phone to now.phone, R.string.power to now.power, R.string.space to now.space)
    for ((name, facts) in groups) Group(name) {
        for (fact in facts) Row(Modifier.fillMaxWidth().padding(16.dp, 10.dp).semantics(mergeDescendants = true) {}, Arrangement.spacedBy(16.dp)) {
            Text(stringResource(fact.name), Modifier.weight(0.8f), MaterialTheme.colorScheme.onSurfaceVariant)
            Text(fact.value, Modifier.weight(1f), textAlign = TextAlign.End)
        }
    }
    if (report) Column(Modifier.padding(horizontal = 16.dp), Arrangement.spacedBy(12.dp)) {
        Text(stringResource(R.string.copy_text), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        FilledTonalButton({
            val report = buildString {
                append("AIDIter ${BuildConfig.VERSION_NAME}\n${joined(tag, title, text)}\n")
                for ((name, facts) in groups) {
                    append("\n${context.getString(name)}\n")
                    for (fact in facts) append("${context.getString(fact.name)}: ${fact.value}\n")
                }
            }
            (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText(title, report))
            copied = true
        }, Modifier.fillMaxWidth().heightIn(48.dp)) { Text(stringResource(if (copied) R.string.copied else R.string.copy)) }
    }
}

/** A page over the chats, with a way back. */
@Composable
internal fun Sheet(@StringRes title: Int?, back: () -> Unit, step: Int = 0, bottom: (@Composable () -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) {
    BackHandler(onBack = back)
    val bar = TopAppBarDefaults.pinnedScrollBehavior(rememberTopAppBarState())
    Scaffold(
        Modifier.nestedScroll(bar.nestedScrollConnection),
        topBar = {
            Column {
                TopAppBar(
                    title = { if (title != null) Text(stringResource(title), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMediumEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = { IconButton(back, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.back), stringResource(R.string.back)) } },
                    scrollBehavior = bar,
                )
                if (step > 0) Steps(step)
            }
        },
        bottomBar = { if (bottom != null) Surface(color = MaterialTheme.colorScheme.surface) { Box(Modifier.fillMaxWidth().navigationBarsPadding().padding(16.dp, 12.dp), Alignment.Center) { Box(Modifier.widthIn(max = 520.dp)) { bottom() } } } },
    ) { bars ->
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bars), Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(16.dp), Arrangement.spacedBy(24.dp), content = content)
        }
    }
}

@Composable
internal fun Group(@StringRes title: Int, content: @Composable ColumnScope.() -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
    Text(stringResource(title), Modifier.padding(horizontal = 16.dp).semantics { heading() }, MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.titleMedium)
    Surface(Modifier.fillMaxWidth(), MaterialTheme.shapes.extraLarge, MaterialTheme.colorScheme.surfaceContainerHigh) { Column(Modifier.padding(vertical = 8.dp), content = content) }
}

@Composable
internal fun Choice(@StringRes title: Int, @StringRes text: Int, on: Boolean, enabled: Boolean = true, change: (Boolean) -> Unit) = Row(
    Modifier.fillMaxWidth().toggleable(on, enabled, Role.Switch, onValueChange = change).padding(16.dp, 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
) {
    Names(title, stringResource(text), Modifier.weight(1f))
    Switch(on, null, enabled = enabled)
}

@Composable
internal fun Entry(@StringRes title: Int, text: String, @DrawableRes icon: Int? = null, end: @Composable () -> Unit = {}, open: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = open).padding(16.dp, 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
) {
    if (icon != null) Icon(painterResource(icon), null, tint = MaterialTheme.colorScheme.secondary)
    Names(title, text, Modifier.weight(1f))
    end()
}

@Composable
internal fun Names(@StringRes title: Int, text: String, modifier: Modifier) = Column(modifier) {
    Text(stringResource(title), style = MaterialTheme.typography.titleMedium)
    Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
}

/** Something that needs a look. */
@Composable
internal fun Said(text: String) = Surface(Modifier.fillMaxWidth().padding(12.dp, 4.dp).semantics { liveRegion = LiveRegionMode.Polite }, MaterialTheme.shapes.large, LocalSigns.current.lookWash, LocalSigns.current.onLookWash) {
    Text(text, Modifier.padding(16.dp, 12.dp), style = MaterialTheme.typography.bodyMedium)
}
