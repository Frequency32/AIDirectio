package aiditer.aid

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

/** How far the setup is. */
@Composable
internal fun Steps(now: Int) {
    val said = stringResource(R.string.step, now.toString(), "3")
    Row(Modifier.fillMaxWidth().padding(24.dp, 4.dp, 24.dp, 0.dp).clearAndSetSemantics { contentDescription = said }, Arrangement.spacedBy(6.dp)) {
        for (one in 1..3) Box(Modifier.weight(1f).height(3.dp).background(if (one <= now) MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.outlineVariant, CircleShape))
    }
}

/** One of a few big ways to go. The first is lacquered. */
@Composable
private fun Way(@DrawableRes icon: Int, @StringRes title: Int, @StringRes text: Int, first: Boolean = false, @StringRes over: Int? = null, go: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val back = if (first) colors.primaryContainer else colors.surfaceContainerHigh
    val front = if (first) colors.onPrimaryContainer else colors.onSurface
    Surface(go, Modifier.fillMaxWidth(), shape = MaterialTheme.shapes.extraLargeIncreased, color = back, contentColor = front, border = BorderStroke(1.dp, if (first) front.copy(alpha = 0.35f) else colors.outlineVariant)) {
        Column(Modifier.background(Brush.linearGradient(listOf(if (first) lerp(back, front, 0.14f) else back, back))).padding(24.dp, 20.dp), Arrangement.spacedBy(8.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(painterResource(icon), null, Modifier.size(30.dp), if (first) front else colors.secondary)
                    if (over != null) Text(stringResource(over), style = MaterialTheme.typography.labelLarge)
                }
                Icon(painterResource(R.drawable.next), null)
            }
            Text(stringResource(title), style = MaterialTheme.typography.headlineSmall)
            Text(stringResource(text), color = if (first) front.copy(alpha = 0.85f) else colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

@Composable
internal fun Choose(brain: Brain) = Frame({
    Way(R.drawable.phone, R.string.choose_phone, R.string.choose_phone_text, first = true) { brain.choose("phone") }
    Spacer(Modifier.height(12.dp))
    Way(R.drawable.home, R.string.choose_home, R.string.choose_home_text) { brain.choose("home") }
    LanguageButton()
}) {
    Plaque(MaterialShapes.Cookie12Sided, 136.dp) { Gate(84.dp, it) }
    Spacer(Modifier.height(24.dp))
    Text(stringResource(R.string.choose), Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmallEmphasized, textAlign = TextAlign.Center)
    Text(stringResource(R.string.choose_text), Modifier.padding(0.dp, 12.dp, 0.dp, 24.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge, textAlign = TextAlign.Center)
}

@Composable
private fun Forward(@StringRes text: Int, enabled: Boolean = true, go: () -> Unit) {
    val height = ButtonDefaults.MediumContainerHeight
    Button(go, shapes = ButtonDefaults.shapesFor(height), modifier = Modifier.fillMaxWidth().heightIn(height), enabled = enabled, contentPadding = ButtonDefaults.contentPaddingFor(height)) { Text(stringResource(text), style = ButtonDefaults.textStyleFor(height)) }
}

@Composable
internal fun SetPhone(brain: Brain) = Sheet(R.string.device_open, { brain.choose("") }, 1, { Forward(R.string.next, Library.offers.isNotEmpty()) { brain.setUp(Step.SetSource) } }) { Facts(false) }

/** After the list: to the last page the first time, and later back to the chat. */
private fun on(brain: Brain) = brain.setUp(if (brain.first) Step.SetDone else null)

@Composable
internal fun SetSource(brain: Brain) = Sheet(R.string.source, { brain.setUp(Step.SetPhone) }, 2, { Forward(R.string.next, Library.used != null) { on(brain) } }) {
    Text(stringResource(R.string.source_text), Modifier.padding(horizontal = 8.dp), MaterialTheme.colorScheme.onSurfaceVariant)
    Loads()
    Mine(own = false)
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Way(R.drawable.check, R.string.source_list, R.string.source_list_text, first = true, over = R.string.easiest) { brain.setUp(Step.SetList) }
        Way(R.drawable.find, R.string.source_hub, R.string.source_hub_text) { brain.setUp(Step.SetHub) }
        val pick = picker()
        Way(R.drawable.file, R.string.source_file, R.string.source_file_text, go = pick.second)
        pick.first()
    }
}

@Composable
internal fun SetList(brain: Brain) = Sheet(R.string.recommended, { brain.setUp(Step.SetSource) }, 2, { Forward(R.string.next, Library.used != null) { on(brain) } }) {
    Text(stringResource(R.string.recommended_text), Modifier.padding(horizontal = 8.dp), MaterialTheme.colorScheme.onSurfaceVariant)
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { for (one in Library.offers) Offered(one) }
}

@Composable
internal fun SetDone(brain: Brain) = Sheet(null, { brain.setUp(Step.SetSource) }, 3, { Forward(R.string.start_chatting) { brain.setUp(null) } }) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Plaque(MaterialShapes.Sunny, 136.dp) { Gate(84.dp, it) }
        Spacer(Modifier.height(20.dp))
        Text(stringResource(R.string.done), Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmallEmphasized, textAlign = TextAlign.Center)
    }
    Plain {
        for ((icon, title, text) in listOf(
            Triple(R.drawable.shield, R.string.done_here, R.string.done_here_text), Triple(R.drawable.lock, R.string.done_locked, R.string.done_locked_text),
            Triple(R.drawable.info, R.string.done_wrong, R.string.done_wrong_text), Triple(R.drawable.heat, R.string.done_power, R.string.done_power_text),
        )) Row(Modifier.padding(16.dp, 12.dp), Arrangement.spacedBy(16.dp)) {
            Icon(painterResource(icon), null, tint = MaterialTheme.colorScheme.secondary)
            Names(title, stringResource(text), Modifier.weight(1f))
        }
    }
}

@Composable
internal fun ModelsPage(brain: Brain) = Sheet(R.string.models, { brain.go(Step.Settings) }) {
    Mine(own = true)
    Loads()
    val offers = Library.offers.filter { one -> Library.stored.none { it.id == one.id } }
    if (offers.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title(R.string.recommended)
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { for (one in offers) Offered(one) }
    }
    if (Library.offers.isNotEmpty()) Group(R.string.more_models) {
        Entry(R.string.source_hub, stringResource(R.string.source_hub_text), R.drawable.find, { Next() }) { brain.go(Step.Hub) }
        val pick = picker()
        Entry(R.string.source_file, stringResource(R.string.source_file_text), R.drawable.file, { Next() }, pick.second)
        pick.first()
    }
    Group(R.string.downloads) { Choice(R.string.mobile, R.string.mobile_text, Library.mobile, change = Library::useMobile) }
}

@Composable
private fun Title(@StringRes title: Int) = Text(stringResource(title), Modifier.padding(horizontal = 16.dp).semantics { heading() }, MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.titleMedium)

/** What to show below, and what to do to choose a file. */
@Composable
private fun picker(): Pair<@Composable () -> Unit, () -> Unit> {
    var word by remember { mutableStateOf("") }
    val ask = rememberLauncherForActivityResult(OpenDocument()) { uri -> if (uri != null) word = Library.take(uri) }
    return Pair({ if (word.isNotEmpty()) Trouble(word) }, { word = ""; ask.launch(arrayOf("*/*")) })
}

@Composable
private fun Trouble(word: String) {
    val (title, text) = words(word)
    Said(joined(stringResource(R.string.tag), stringResource(title), stringResource(text)))
}

@Composable
private fun size(bytes: Long) = Formatter.formatShortFileSize(LocalContext.current, bytes)

/** The models on this phone. Without `own`, only those that aren't on our list, for the setup. */
@Composable
private fun Mine(own: Boolean) {
    val some = Library.stored.filter { one -> own || Library.offers.none { it.id == one.id } || one.id == Library.used }
    if (some.isEmpty()) return
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Title(R.string.on_phone)
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            for (one in some) Library.offers.find { it.id == one.id }?.let { Offered(it) } ?: Card(one.id, one.title, one.bytes, null, null) { Stored(one.id, one.title, one.bytes) }
        }
        if (own) Text(stringResource(R.string.used_space, size(Library.stored.sumOf(Stored::bytes)), size(Library.free)), Modifier.padding(horizontal = 16.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    }
}

/** Downloads that aren't from our list. */
@Composable
private fun Loads() {
    val some = Library.loads.filterKeys { id -> Library.offers.none { it.id == id } }
    if (some.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { for ((id, load) in some) Card(id, load.title, load.bytes, null, null) { Loading(id, load) } }
}

@Composable
private fun Card(id: String, title: String, bytes: Long, kind: Int?, about: Int?, actions: @Composable ColumnScope.() -> Unit) {
    val used = Library.used == id
    Surface(Modifier.fillMaxWidth(), MaterialTheme.shapes.extraLarge, MaterialTheme.colorScheme.surfaceContainerHigh, border = if (used) BorderStroke(2.dp, MaterialTheme.colorScheme.secondary) else null) {
        Column(Modifier.padding(20.dp, 16.dp, 20.dp, 12.dp), Arrangement.spacedBy(8.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Column(Modifier.weight(1f)) {
                    if (kind != null) Text(stringResource(kind), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.labelLarge)
                    Text(title, style = MaterialTheme.typography.titleLargeEmphasized)
                }
                Text(size(bytes), Modifier.padding(top = 2.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            }
            if (about != null) Text(stringResource(about), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            actions()
        }
    }
}

@Composable
private fun Offered(one: Offer) = Card(one.id, one.title, one.bytes, one.kind.takeIf { it != 0 }, one.about.takeIf { it != 0 }) {
    val load = Library.loads[one.id]
    when {
        load != null -> Loading(one.id, load)
        Library.stored.any { it.id == one.id } -> Stored(one.id, one.title, one.bytes)
        else -> Get(one)
    }
}

/** The button that downloads, and what has to be asked before. */
@Composable
private fun Get(one: Offer, known: Boolean = true) {
    val context = LocalContext.current
    var asks by remember { mutableStateOf("") }
    // Without this permission the download goes on too, only without a sign of it outside the app.
    val ask = rememberLauncherForActivityResult(RequestPermission()) { }
    val go = { anyway: Boolean ->
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) ask.launch(Manifest.permission.POST_NOTIFICATIONS)
        Library.fetch(one, anyway)
    }
    val next = { if (Library.metered && !Library.mobile) asks = "mobile" else { asks = ""; go(false) } }
    FilledTonalButton({ if (known) next() else asks = "unknown" }, shapes = ButtonDefaults.shapes(), modifier = Modifier.heightIn(48.dp)) { Text(stringResource(R.string.download)) }
    if (asks.isEmpty()) return
    val mobile = asks == "mobile"
    AlertDialog(
        { asks = "" },
        confirmButton = { Button({ if (mobile) { asks = ""; go(true) } else next() }, shapes = ButtonDefaults.shapes()) { Text(stringResource(if (mobile) R.string.download_anyway else R.string.download)) } },
        dismissButton = { TextButton({ asks = "" }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.cancel)) } },
        title = { Text(stringResource(if (mobile) R.string.ask_mobile else R.string.ask_unknown)) },
        text = { Text(if (mobile) stringResource(R.string.ask_mobile_text, one.title, size(one.bytes)) else stringResource(R.string.ask_unknown_text)) },
    )
}

@Composable
private fun Loading(id: String, load: Load) {
    val gone = load.part == 0f && id.startsWith("f") && !load.runs
    if (load.state == "checking" || load.state == "waiting") LinearWavyProgressIndicator(Modifier.fillMaxWidth()) else if (!gone) LinearWavyProgressIndicator({ load.part }, Modifier.fillMaxWidth(), amplitude = { if (load.runs) 1f else 0f })
    if (load.state !in setOf("waiting", "loading", "checking", "paused")) Trouble(load.state)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        val said = when (load.state) {
            "waiting" -> stringResource(R.string.load_waiting)
            "checking" -> stringResource(R.string.load_checking)
            else -> if (gone) "" else stringResource(R.string.load_part, size((load.bytes * load.part).toLong()), size(load.bytes))
        }
        Text(said, Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }, MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        if (!load.runs) TextButton({ Library.drop(id) }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.cancel)) }
        // A copied file begins anew, so there is nothing to pause.
        if (id.startsWith("f") && id.length < 32) { if (load.runs) FilledTonalButton({ Library.pause(id) }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.stop)) } }
        else if (load.runs) FilledTonalButton({ Library.pause(id) }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.pause)) }
        else FilledTonalButton({ Library.goOn(id, load.state == "needs-wifi") }, shapes = ButtonDefaults.shapes()) { Text(stringResource(if (load.state == "needs-wifi") R.string.download_anyway else R.string.go_on)) }
    }
}

@Composable
private fun Stored(id: String, title: String, bytes: Long) {
    var sure by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        if (Library.used == id) Row(Modifier.heightIn(48.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.check), null, tint = MaterialTheme.colorScheme.secondary)
            Text(stringResource(R.string.in_use), color = MaterialTheme.colorScheme.secondary, style = MaterialTheme.typography.labelLarge)
        } else FilledTonalButton({ Library.use(id) }, shapes = ButtonDefaults.shapes(), modifier = Modifier.heightIn(48.dp)) { Text(stringResource(R.string.use)) }
        IconButton({ sure = true }, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.bin), stringResource(R.string.delete_model, title)) }
    }
    if (sure) AlertDialog(
        { sure = false },
        confirmButton = { Button({ sure = false; Library.delete(id) }, shapes = ButtonDefaults.shapes(), colors = ButtonDefaults.buttonColors(MaterialTheme.colorScheme.error, MaterialTheme.colorScheme.onError)) { Text(stringResource(R.string.delete)) } },
        dismissButton = { TextButton({ sure = false }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.keep)) } },
        title = { Text(stringResource(R.string.delete_model_title, title)) }, text = { Text(stringResource(R.string.delete_model_text, size(bytes))) },
    )
}

/** Hugging Face: the token, if wanted, and the search. */
@Composable
internal fun HubPage(brain: Brain, back: () -> Unit, step: Int = 0) = Sheet(R.string.hub, back, step, if (step == 0) null else ({ Forward(R.string.next, Library.used != null) { on(brain) } })) {
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    var open by remember { mutableStateOf(false) }
    var token by remember { mutableStateOf(Library.token) }
    /** What came of checking it: asking, good, bad or offline. */
    var checked by remember { mutableStateOf("") }
    var saved by remember { mutableStateOf(Library.token) }
    Plain {
        Entry(R.string.token, stringResource(if (saved.isEmpty()) R.string.token_text else R.string.token_saved), R.drawable.key, { Icon(painterResource(if (open) R.drawable.down else R.drawable.next), null, tint = MaterialTheme.colorScheme.onSurfaceVariant) }) { open = !open }
        AnimatedVisibility(open) {
            Column(Modifier.padding(16.dp, 4.dp, 16.dp, 12.dp), Arrangement.spacedBy(12.dp)) {
                TextField(
                    token, { token = it.trim().take(200); checked = "" }, Modifier.fillMaxWidth(), singleLine = true, shape = RoundedCornerShape(20.dp), placeholder = { Text("hf_…") },
                    visualTransformation = PasswordVisualTransformation(), keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
                    colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent), label = { Text(stringResource(R.string.token)) },
                )
                val said = when (checked) { "asking" -> R.string.token_checking; "good" -> R.string.token_good; "bad" -> R.string.token_bad; "offline" -> R.string.model_offline_text; else -> null }
                if (said != null) Text(stringResource(said), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, if (checked == "good") LocalSigns.current.private else if (checked == "asking") MaterialTheme.colorScheme.onSurfaceVariant else LocalSigns.current.look, style = MaterialTheme.typography.bodyMedium)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton({
                        checked = "asking"
                        val now = token
                        scope.launch { val word = try { if (Hub.knows(now)) "good" else "bad" } catch (_: Problem) { "offline" }; if (token == now) checked = word }
                    }, shapes = ButtonDefaults.shapes(), enabled = token.isNotEmpty() && checked != "asking") { Text(stringResource(R.string.token_check)) }
                    Button({ brain.keepToken(token); saved = token; open = false; focus.clearFocus() }, shapes = ButtonDefaults.shapes(), enabled = token != saved) { Text(stringResource(R.string.save)) }
                }
                Text(stringResource(R.string.token_about), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
    var words by remember { mutableStateOf("") }
    var found by remember { mutableStateOf<List<Found>?>(null) }
    var busy by remember { mutableStateOf(false) }
    var word by remember { mutableStateOf("") }
    val search = {
        if (words.isNotBlank() && !busy) {
            busy = true; word = ""; focus.clearFocus()
            scope.launch { try { found = Hub.search(words, Library.token, biggest(Library.memory)) } catch (problem: Problem) { word = problem.word } finally { busy = false } }
        }
    }
    TextField(
        words, { words = it.take(100) }, Modifier.fillMaxWidth(), singleLine = true, shape = RoundedCornerShape(28.dp), placeholder = { Text(stringResource(R.string.hub_search)) },
        trailingIcon = { IconButton({ search() }, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.find), stringResource(R.string.hub_search)) } },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions(onSearch = { search() }),
        colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
    )
    if (word.isNotEmpty()) Trouble(word)
    Loads()
    if (busy) Box(Modifier.fillMaxWidth(), Alignment.Center) { LoadingIndicator() } else found?.let { all ->
        if (all.isEmpty()) Text(stringResource(R.string.hub_nothing), Modifier.padding(horizontal = 8.dp), MaterialTheme.colorScheme.onSurfaceVariant)
        else Plain {
            for (one in all) Row(Modifier.fillMaxWidth().padding(16.dp, 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                val offer = one.offer
                Column(Modifier.weight(1f)) {
                    Text(one.name, style = MaterialTheme.typography.titleMedium)
                    Text(if (offer == null) one.owner else "${one.owner} · ${size(offer.bytes)}", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
                val why = when {
                    one.gated && Library.token.isEmpty() -> R.string.hub_token
                    offer == null -> R.string.hub_none
                    offer.bytes > biggest(Library.memory) -> R.string.hub_big
                    Library.stored.any { it.id == offer.id } -> R.string.hub_there
                    Library.loads.containsKey(offer.id) -> R.string.load_now
                    else -> null
                }
                if (why != null) Text(stringResource(why), Modifier.weight(0.6f), if (why == R.string.hub_there || why == R.string.load_now) MaterialTheme.colorScheme.secondary else LocalSigns.current.look, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.End)
                else Get(offer!!, known = false)
            }
        }
    }
    Text(stringResource(R.string.hub_about), Modifier.padding(horizontal = 8.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    if (step == 0) Mine(own = true)
}
