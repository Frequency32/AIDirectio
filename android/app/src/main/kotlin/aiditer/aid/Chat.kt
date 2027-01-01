package aiditer.aid

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.ToggleButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.rememberDrawerState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

@Composable
fun Chat(brain: Brain) {
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    // Swiping from the side stays free for Android's own way back.
    ModalNavigationDrawer({ Chats(brain, drawer) { scope.launch { drawer.close() } } }, drawerState = drawer, gesturesEnabled = drawer.isOpen) {
        Talk(brain) { focus.clearFocus(); brain.refresh(); scope.launch { drawer.open() } }
    }
}

@Composable
private fun Talk(brain: Brain, chats: () -> Unit) {
    var about by remember { mutableStateOf(false) }
    val list = rememberLazyListState()
    val below by remember { derivedStateOf { !list.canScrollForward } }
    // Follows the answer, unless the reader has gone up.
    var follow by remember { mutableStateOf(true) }
    LaunchedEffect(list.isScrollInProgress) { if (!list.isScrollInProgress) follow = below }
    LaunchedEffect(brain.said.size) { follow = true }
    LaunchedEffect(brain.said.size, brain.answer, brain.note) {
        val last = list.layoutInfo.totalItemsCount - 1
        if (follow && last >= 0) list.scrollToItem(last, Int.MAX_VALUE / 2)
    }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Models(brain) },
                navigationIcon = { IconButton(chats, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.menu), stringResource(R.string.chats)) } },
                actions = {
                    IconButton(brain::fresh, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.add), stringResource(R.string.new_chat)) }
                    IconButton({ about = true; brain.measure() }, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.shield), stringResource(R.string.connection)) }
                },
            )
        },
        bottomBar = { Write(brain) },
    ) { bars ->
        Column(Modifier.fillMaxSize().padding(bars), horizontalAlignment = Alignment.CenterHorizontally) {
            NewVersion(brain.news)
            if (brain.loose || brain.unsaved.isNotEmpty()) Unsaved(brain.unsaved)
            if (brain.said.isEmpty()) Empty(brain.unsaved.isEmpty()) else LazyColumn(
                Modifier.widthIn(max = 720.dp).fillMaxSize(), list, PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                itemsIndexed(brain.said) { _, one -> Box(Modifier.animateItem(placementSpec = null, fadeOutSpec = null)) { if (one.mine) Mine(one.text) else Answer(one.text) } }
                brain.answer?.let { now -> item { if (now.isEmpty()) Busy(brain.thinking) else Answer(now) } }
                if (brain.note.isNotEmpty()) item { Note(brain.note) }
                if (brain.unanswered) item { FilledTonalButton({ brain.ask(again = true) }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.again)) } }
            }
        }
    }
    if (about) Connection(brain) { about = false }
}

@Composable
private fun Unsaved(word: String) = Surface(Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(horizontal = 12.dp).semantics { liveRegion = LiveRegionMode.Polite }, MaterialTheme.shapes.large, LocalSigns.current.lookWash, LocalSigns.current.onLookWash) {
    Row(Modifier.padding(16.dp, 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Icon(painterResource(R.drawable.info), null, tint = LocalSigns.current.look)
        Text(stringResource(reason(word)), style = MaterialTheme.typography.bodyMedium)
    }
}

/** A new version of this app. Its button updates right here. */
@Composable
internal fun NewVersion(news: News) {
    if (news.version.isEmpty()) return
    Surface(Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(12.dp, 0.dp, 12.dp, 8.dp).semantics { liveRegion = LiveRegionMode.Polite }, MaterialTheme.shapes.large, MaterialTheme.colorScheme.secondaryContainer) {
        Row(Modifier.padding(16.dp, 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            val progress = news.progress
            val text = when {
                progress == 1f -> stringResource(R.string.update_asks)
                progress != null -> stringResource(R.string.update_loading)
                news.trouble.isNotEmpty() -> words(news.trouble).let { (title, text) -> joined(stringResource(R.string.tag), stringResource(title), stringResource(text)) }
                else -> stringResource(R.string.update_ready, news.version)
            }
            Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
            if (progress == null) Button(news::update, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.update)) }
            else CircularProgressIndicator({ progress })
        }
    }
}

/** Why a chat isn't saved. */
internal fun reason(word: String): Int = when (word) {
    "" -> R.string.unsaved
    "chats-not-allowed" -> R.string.unsaved_not_allowed
    "chats-away" -> R.string.unsaved_away
    else -> R.string.unsaved_other
}

@Composable
private fun Empty(saved: Boolean) = Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(32.dp), Arrangement.Center, Alignment.CenterHorizontally) {
    Plaque(MaterialShapes.Cookie12Sided, 144.dp) { Gate(88.dp, it) }
    Spacer(Modifier.height(24.dp))
    Text(stringResource(R.string.empty), Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmallEmphasized, textAlign = TextAlign.Center)
    Spacer(Modifier.height(12.dp))
    Text(stringResource(if (saved) R.string.empty_text else R.string.empty_unsaved), color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
}

@Composable
private fun Models(brain: Brain) {
    var open by remember { mutableStateOf(false) }
    Box {
        TextButton({ open = true }, enabled = brain.models.size > 1 && brain.answer == null, shapes = ButtonDefaults.shapes(), colors = ButtonDefaults.textButtonColors(disabledContentColor = MaterialTheme.colorScheme.onSurface)) {
            Text(brain.models.getOrNull(brain.model)?.title ?: "", Modifier.weight(1f, false), style = MaterialTheme.typography.titleLargeEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (brain.models.size > 1) Icon(painterResource(R.drawable.down), stringResource(R.string.choose_model))
        }
        DropdownMenu(open, { open = false }) {
            brain.models.forEachIndexed { place, one ->
                DropdownMenuItem({ Text(one.title) }, { brain.model = place; open = false }, trailingIcon = { if (place == brain.model) Icon(painterResource(R.drawable.check), stringResource(R.string.chosen)) })
            }
        }
    }
}

@Composable
private fun Mine(text: String) = Box(Modifier.fillMaxWidth(), Alignment.CenterEnd) {
    Surface(Modifier.padding(start = 48.dp), RoundedCornerShape(28.dp, 28.dp, 8.dp, 28.dp), MaterialTheme.colorScheme.primary) {
        SelectionContainer { Text(text, Modifier.padding(20.dp, 14.dp), style = MaterialTheme.typography.bodyLarge) }
    }
}

@Composable
private fun Answer(text: String) = SelectionContainer {
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
        for (piece in remember(text) { format(text) }) {
            if (piece.code) Surface(shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.surfaceContainerHigh) {
                Text(piece.parts.single(), Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(16.dp), fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodyMedium, softWrap = false)
            } else Text(bold(piece.parts), style = MaterialTheme.typography.bodyLarge)
        }
    }
}

private fun bold(parts: List<String>): AnnotatedString = buildAnnotatedString {
    parts.forEachIndexed { place, one -> if (place % 2 == 1) withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(one) } else append(one) }
}

@Composable
private fun Busy(thinking: Boolean) = Row(Modifier.semantics { liveRegion = LiveRegionMode.Polite }, Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Plaque(MaterialShapes.Cookie9Sided, 56.dp) { Gate(36.dp, it, awake = true) }
    Text(stringResource(if (thinking) R.string.thinking else R.string.getting_ready), color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
internal fun Note(word: String) {
    val text = when (word) {
        "cut-off" -> stringResource(R.string.cut_off)
        "shortened" -> stringResource(R.string.shortened)
        "part" -> stringResource(R.string.part)
        "not-saved" -> stringResource(R.string.not_saved)
        else -> words(word).let { (title, text) -> joined(stringResource(R.string.tag), stringResource(title), stringResource(text)) }
    }
    Surface(Modifier.semantics { liveRegion = LiveRegionMode.Polite }, MaterialTheme.shapes.large, LocalSigns.current.lookWash, LocalSigns.current.onLookWash) { Text(text, Modifier.padding(16.dp)) }
}

@Composable
private fun Write(brain: Brain) = Surface(color = MaterialTheme.colorScheme.surface) {
    Box(Modifier.fillMaxWidth().navigationBarsPadding().imePadding(), Alignment.Center) {
        Column(Modifier.widthIn(max = 720.dp).padding(start = 12.dp, end = 12.dp, bottom = 12.dp)) {
            AnimatedVisibility(brain.answer != null) { LinearWavyProgressIndicator(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) }
            Surface(shape = MaterialTheme.shapes.extraLargeIncreased, color = MaterialTheme.colorScheme.surfaceContainerHigh, border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant), shadowElevation = 6.dp) {
                Column(Modifier.padding(8.dp)) {
                    TextField(
                        brain.draft, { if (it.length <= 50_000) brain.draft = it }, Modifier.fillMaxWidth(),
                        placeholder = { Text(stringResource(R.string.write)) }, maxLines = 6,
                        colors = TextFieldDefaults.colors(focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent, focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
                    )
                    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                        ToggleButton(brain.think, { brain.think = it }, Modifier.heightIn(48.dp)) { Text(stringResource(R.string.think)) }
                        val busy = brain.answer != null
                        FilledIconButton({ if (busy) brain.stop() else brain.ask() }, IconButtonDefaults.shapes(), Modifier.size(72.dp, 52.dp), enabled = busy || brain.draft.isNotBlank()) {
                            Icon(painterResource(if (busy) R.drawable.stop else R.drawable.send), stringResource(if (busy) R.string.stop else R.string.send))
                        }
                    }
                }
            }
        }
    }
}

/** Says only what was measured just now. */
@Composable
private fun Connection(brain: Brain, close: () -> Unit) {
    var sure by remember { mutableStateOf(false) }
    ModalBottomSheet(close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.padding(24.dp, 0.dp, 24.dp, 24.dp), Arrangement.spacedBy(4.dp)) {
            Text(stringResource(R.string.connection), Modifier.semantics { heading() }.padding(bottom = 12.dp), style = MaterialTheme.typography.headlineMediumEmphasized)
            val way = brain.way
            if (way == null) Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) { LoadingIndicator(); Text(stringResource(R.string.measuring)) } else {
                Fact(way.pageSafe, if (way.pageSafe) R.string.page_safe else R.string.page_unknown)
                Fact(way.tunnelSafe, if (way.tunnelSafe) R.string.tunnel_safe else R.string.tunnel_unknown)
                Fact(true, if (way.direct) R.string.direct else R.string.relayed)
            }
            Text(stringResource(R.string.home_is, brain.host), Modifier.padding(vertical = 12.dp), MaterialTheme.colorScheme.onSurfaceVariant)
            FilledTonalButton({ sure = true }, shapes = ButtonDefaults.shapes(), modifier = Modifier.fillMaxWidth(), colors = ButtonDefaults.filledTonalButtonColors(MaterialTheme.colorScheme.errorContainer, MaterialTheme.colorScheme.onErrorContainer)) { Text(stringResource(R.string.remove)) }
        }
    }
    if (sure) AlertDialog(
        { sure = false },
        confirmButton = { Button({ sure = false; close(); brain.remove() }, shapes = ButtonDefaults.shapes(), colors = ButtonDefaults.buttonColors(MaterialTheme.colorScheme.error, MaterialTheme.colorScheme.onError)) { Text(stringResource(R.string.remove)) } },
        dismissButton = { TextButton({ sure = false }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.keep)) } },
        title = { Text(stringResource(R.string.remove_title)) }, text = { Text(stringResource(R.string.remove_text)) },
    )
}

@Composable
private fun Fact(good: Boolean, text: Int) = ListItem(
    leadingContent = { Icon(painterResource(if (good) R.drawable.check else R.drawable.info), null, tint = if (good) LocalSigns.current.private else LocalSigns.current.look) },
    colors = ListItemDefaults.colors(containerColor = Color.Transparent), headlineContent = { Text(stringResource(text)) },
)
