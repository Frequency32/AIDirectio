package aiditer.aid

import android.app.Activity
import android.app.LocaleManager
import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import android.icu.text.LocaleDisplayNames
import android.icu.util.ULocale
import android.os.Build
import android.os.LocaleList
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import java.util.Locale

/** Each under its own name, so that everybody finds theirs. The texts are in `res/values-…`; `res/xml/languages.xml` names the same ones. */
internal val LANGUAGES = linkedMapOf(
    "en" to "English",
    "de" to "Deutsch",
    "es-ES" to "Español (España)",
    "es-419" to "Español (Latinoamérica)",
    "fr" to "Français",
    "pt-BR" to "Português (Brasil)",
    "pt-PT" to "Português (Portugal)",
    "zh-Hans" to "简体中文",
    "zh-Hant" to "繁體中文",
)

/** The language here for one of the phone's, or null. The same rules as in the desktop app. */
internal fun matching(one: Locale): String? = when (one.language) {
    "en", "de", "fr" -> one.language
    "pt" -> if (one.country == "BR") "pt-BR" else "pt-PT"
    "es" -> if (one.country in listOf("", "ES")) "es-ES" else "es-419"
    "zh" -> if (one.script != "Hans" && (one.script == "Hant" || one.country in listOf("TW", "HK", "MO"))) "zh-Hant" else "zh-Hans"
    else -> null
}

private fun LocaleList.known() = (0 until size()).firstNotNullOfOrNull { matching(get(it)) }

/** What the app takes if it follows the phone. */
private fun phones(context: Context): String =
    (if (Build.VERSION.SDK_INT >= 33) context.getSystemService(LocaleManager::class.java).systemLocales else Resources.getSystem().configuration.locales).known() ?: "en"

private fun kept(context: Context) = context.getSharedPreferences("app", Context.MODE_PRIVATE)

/** Nothing if it follows the phone. From Android 13 on, Android remembers it, and it can be changed in Android's settings too. */
private fun chosen(context: Context): String =
    if (Build.VERSION.SDK_INT >= 33) context.getSystemService(LocaleManager::class.java).applicationLocales.known().orEmpty()
    else kept(context).getString("language", "").orEmpty().takeIf { it in LANGUAGES }.orEmpty()

private fun choose(activity: Activity, language: String) {
    if (Build.VERSION.SDK_INT >= 33) {
        activity.getSystemService(LocaleManager::class.java).applicationLocales = LocaleList.forLanguageTags(language)
    } else {
        kept(activity).edit().putString("language", language).commit()
        activity.recreate()
    }
}

/** Only before Android 13: what has to be different from the phone, or null. */
internal fun pinned(context: Context): Configuration? {
    if (Build.VERSION.SDK_INT >= 33) return null
    val language = chosen(context).ifEmpty { return null }
    // 0 leaves the size of the letters as the phone has it.
    return Configuration().apply { fontScale = 0f; setLocale(Locale.forLanguageTag(language)) }
}

/** The language of the texts, which isn't always the phone's. For numbers. */
internal fun Context.spoken(): Locale = Locale.forLanguageTag(getString(R.string.tag))

/** A title and sentences in one text. Chinese has marks of its own and no spaces between them. `tag` is the language of the texts. */
internal fun joined(tag: String, title: String, vararg sentences: String): String =
    if (tag.startsWith("zh")) "$title。${sentences.joinToString("")}" else "$title. ${sentences.joinToString(" ")}"

/** The name of the chosen language, for a line in the settings. */
@Composable
internal fun languageNow(): String {
    val context = LocalContext.current
    // Android tells of a change through the configuration.
    LocalConfiguration.current
    return LANGUAGES[chosen(context)] ?: "${stringResource(R.string.language_system)} · ${LANGUAGES[phones(context)]}"
}

/** Opens the list. Shows the language by its own name, because whoever needs it can't read the others. */
@Composable
internal fun LanguageButton() {
    var open by remember { mutableStateOf(false) }
    val title = stringResource(R.string.language)
    val name = LANGUAGES[stringResource(R.string.tag)].orEmpty()
    TextButton({ open = true }, modifier = Modifier.padding(top = 8.dp).heightIn(48.dp).semantics { contentDescription = "$title: $name" }, shapes = ButtonDefaults.shapes()) {
        Icon(painterResource(R.drawable.language), null, Modifier.size(20.dp))
        Spacer(Modifier.width(8.dp))
        Text(name)
    }
    if (open) LanguageSheet { open = false }
}

@Composable
internal fun LanguageSheet(close: () -> Unit) {
    val context = LocalContext.current
    val activity = context as Activity
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val now = remember { chosen(context) }
    // Under each name what it is called in the language of the page.
    val spoken = stringResource(R.string.tag)
    val names = remember(spoken) { LocaleDisplayNames.getInstance(ULocale.forLanguageTag(spoken), LocaleDisplayNames.DialectHandling.DIALECT_NAMES) }
    fun pick(language: String) {
        scope.launch { sheet.hide() }.invokeOnCompletion {
            close()
            if (language != now) choose(activity, language)
        }
    }
    ModalBottomSheet(close, sheetState = sheet) {
        Column(Modifier.verticalScroll(rememberScrollState()).selectableGroup().padding(16.dp, 0.dp, 16.dp, 24.dp), Arrangement.spacedBy(4.dp)) {
            Text(stringResource(R.string.language), Modifier.semantics { heading() }.padding(8.dp, 0.dp, 8.dp, 12.dp), style = MaterialTheme.typography.headlineMediumEmphasized)
            One(stringResource(R.string.language_system), LANGUAGES[phones(context)], now.isEmpty()) { pick("") }
            HorizontalDivider(Modifier.padding(16.dp, 4.dp))
            for ((language, name) in LANGUAGES) {
                val called = names.localeDisplayName(language).replaceFirstChar { it.titlecase(Locale.forLanguageTag(spoken)) }
                One(name, called.takeIf { it != name }, language == now) { pick(language) }
            }
        }
    }
}

@Composable
private fun One(name: String, note: String?, on: Boolean, pick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.large).background(if (on) colors.secondaryContainer else Color.Transparent)
            .selectable(on, role = Role.RadioButton, onClick = pick).heightIn(56.dp).padding(16.dp, 8.dp),
        Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(name, color = if (on) colors.onSecondaryContainer else colors.onSurface, style = MaterialTheme.typography.bodyLarge, fontWeight = if (on) FontWeight.SemiBold else null)
            if (note != null) Text(note, color = if (on) colors.onSecondaryContainer else colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
        if (on) Icon(painterResource(R.drawable.check), null, tint = colors.onSecondaryContainer)
    }
}
