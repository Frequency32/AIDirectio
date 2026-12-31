package aidirectio.aid

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DrawerState
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.NavigationDrawerItem
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** The chats that are saved at home. They are asked for whenever this opens, and never kept on the phone. */
@Composable
fun Chats(brain: Brain, drawer: DrawerState, close: () -> Unit) {
    var words by remember { mutableStateOf("") }
    var naming by remember { mutableStateOf<Listed?>(null) }
    var deleting by remember { mutableStateOf<Listed?>(null) }
    // The next time it opens, it shows every chat again.
    LaunchedEffect(drawer.isClosed) { if (drawer.isClosed) { words = ""; brain.search("") } }
    ModalDrawerSheet(drawer) {
        Column(Modifier.padding(horizontal = 16.dp), Arrangement.spacedBy(12.dp)) {
            Row(Modifier.padding(start = 8.dp, top = 16.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                House(40.dp, MaterialTheme.colorScheme.secondary)
                Text(stringResource(R.string.chats), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMediumEmphasized)
            }
            FilledTonalButton({ brain.fresh(); close() }, shapes = ButtonDefaults.shapes(), modifier = Modifier.fillMaxWidth()) { Text(stringResource(R.string.new_chat)) }
            if (brain.unsaved.isNotEmpty()) Text(stringResource(reason(brain.unsaved)), Modifier.padding(12.dp), MaterialTheme.colorScheme.onSurfaceVariant)
            else if (brain.chats.isNotEmpty()) TextField(
                words, { words = it.take(200); brain.search(words) }, Modifier.fillMaxWidth(), singleLine = true, shape = RoundedCornerShape(28.dp),
                placeholder = { Text(stringResource(R.string.search)) },
                colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
            )
            if (brain.hint.isNotEmpty()) Note(brain.hint)
            val shown = brain.found ?: brain.chats
            if (shown.isEmpty() && brain.unsaved.isEmpty() && brain.hint.isEmpty()) {
                Text(stringResource(if (brain.found == null) R.string.no_chats else R.string.nothing_found), Modifier.padding(12.dp), MaterialTheme.colorScheme.onSurfaceVariant)
            }
            LazyColumn(Modifier.weight(1f)) {
                items(shown, Listed::id) { one ->
                    NavigationDrawerItem(
                        {
                            Column(Modifier.padding(vertical = 8.dp)) {
                                Text(one.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (one.place.isNotEmpty()) Text(one.place, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall)
                            }
                        },
                        one.id == brain.current, { brain.show(one.id, close) },
                        badge = { More(one.name, { naming = one }, { deleting = one }) },
                    )
                }
            }
            if (hasWallpaperColors) Choice(R.string.wallpaper, R.string.wallpaper_text, brain.wallpaper, brain::useWallpaper)
            Choice(R.string.news, R.string.news_text, brain.news.on, brain.news::use)
        }
    }
    naming?.let { one ->
        var name by remember(one) { mutableStateOf(TextFieldValue(one.name, TextRange(0, one.name.length))) }
        val field = remember { FocusRequester() }
        LaunchedEffect(one) { field.requestFocus() }
        AlertDialog(
            { naming = null },
            confirmButton = { Button({ naming = null; brain.rename(one.id, name.text, words) }, shapes = ButtonDefaults.shapes(), enabled = name.text.isNotBlank()) { Text(stringResource(R.string.save)) } },
            dismissButton = { TextButton({ naming = null }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.cancel)) } },
            title = { Text(stringResource(R.string.rename_title)) }, text = { TextField(name, { if (it.text.length <= 80) name = it }, Modifier.focusRequester(field), singleLine = true) },
        )
    }
    deleting?.let { one ->
        AlertDialog(
            { deleting = null },
            confirmButton = {
                Button({ deleting = null; brain.delete(one.id, words) }, shapes = ButtonDefaults.shapes(), colors = ButtonDefaults.buttonColors(MaterialTheme.colorScheme.error, MaterialTheme.colorScheme.onError)) { Text(stringResource(R.string.delete)) }
            },
            dismissButton = { TextButton({ deleting = null }, shapes = ButtonDefaults.shapes()) { Text(stringResource(R.string.keep)) } },
            title = { Text(stringResource(R.string.delete_title)) }, text = { Text(stringResource(R.string.delete_text, one.name)) },
        )
    }
}

@Composable
private fun Choice(@StringRes title: Int, @StringRes text: Int, on: Boolean, change: (Boolean) -> Unit) = Row(
    Modifier.padding(bottom = 12.dp).fillMaxWidth().clip(MaterialTheme.shapes.large).background(MaterialTheme.colorScheme.surfaceContainerHighest).toggleable(on, role = Role.Switch, onValueChange = change).padding(16.dp, 12.dp),
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f)) {
        Text(stringResource(title), style = MaterialTheme.typography.titleMedium)
        Text(stringResource(text), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
    }
    Switch(on, null)
}

@Composable
private fun More(name: String, rename: () -> Unit, delete: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton({ open = true }, IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.more), stringResource(R.string.more, name)) }
        DropdownMenu(open, { open = false }) {
            DropdownMenuItem({ Text(stringResource(R.string.rename)) }, { open = false; rename() })
            DropdownMenuItem({ Text(stringResource(R.string.delete)) }, { open = false; delete() })
        }
    }
}
