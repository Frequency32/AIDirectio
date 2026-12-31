package aidirectio.aid

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight

// AIDirectio's own colours, as on the computer: emerald lacquer and brass. See docs/DESIGN.md.
private val light = lightColorScheme(
    primary = Color(0xFF1B4A3B), onPrimary = Color(0xFFF6EBCF), primaryContainer = Color(0xFF143D31), onPrimaryContainer = Color(0xFFF0DFB4),
    secondary = Color(0xFF7D5F22), onSecondary = Color.White, secondaryContainer = Color(0xFFEFE3C6), onSecondaryContainer = Color(0xFF3D2C08),
    tertiary = Color(0xFF4C5D54), onTertiary = Color.White, tertiaryContainer = Color(0xFFD5E3DA), onTertiaryContainer = Color(0xFF1D2C25),
    error = Color(0xFFB3261E), onError = Color.White, errorContainer = Color(0xFFFBE3E0), onErrorContainer = Color(0xFF8C1D18),
    background = Color(0xFFEFF3EF), onBackground = Color(0xFF10201A), surface = Color(0xFFEFF3EF), onSurface = Color(0xFF10201A),
    surfaceVariant = Color(0xFFDCE5DE), onSurfaceVariant = Color(0xFF4C5D54), outline = Color(0xFF73847B), outlineVariant = Color(0xFFCCD6CF),
    surfaceBright = Color(0xFFFBFDFB), surfaceDim = Color(0xFFD5DDD7), surfaceContainerLowest = Color.White, surfaceContainerLow = Color(0xFFF8FAF7),
    surfaceContainer = Color(0xFFE9EFEA), surfaceContainerHigh = Color(0xFFFBFDFB), surfaceContainerHighest = Color(0xFFDDE5DF),
    inverseSurface = Color(0xFF10201A), inverseOnSurface = Color(0xFFEFF3EF), inversePrimary = Color(0xFFE2C98F),
)
private val dark = darkColorScheme(
    primary = Color(0xFFE2C98F), onPrimary = Color(0xFF261C05), primaryContainer = Color(0xFF143A2E), onPrimaryContainer = Color(0xFFF0DFB4),
    secondary = Color(0xFFD9BE85), onSecondary = Color(0xFF2A2006), secondaryContainer = Color(0xFF33301F), onSecondaryContainer = Color(0xFFEEDFB6),
    tertiary = Color(0xFFA5B4AB), onTertiary = Color(0xFF16231D), tertiaryContainer = Color(0xFF26362F), onTertiaryContainer = Color(0xFFD5E3DA),
    error = Color(0xFFFF8F85), onError = Color(0xFF450A06), errorContainer = Color(0xFF3B1A18), onErrorContainer = Color(0xFFFFB9B2),
    background = Color(0xFF0A110E), onBackground = Color(0xFFEDF1EA), surface = Color(0xFF0A110E), onSurface = Color(0xFFEDF1EA),
    surfaceVariant = Color(0xFF26362F), onSurfaceVariant = Color(0xFFA5B4AB), outline = Color(0xFF6B7F75), outlineVariant = Color(0xFF26362F),
    surfaceBright = Color(0xFF26362F), surfaceDim = Color(0xFF070C0A), surfaceContainerLowest = Color(0xFF070C0A), surfaceContainerLow = Color(0xFF0F1814),
    surfaceContainer = Color(0xFF131E19), surfaceContainerHigh = Color(0xFF192620), surfaceContainerHighest = Color(0xFF22312A),
    inverseSurface = Color(0xFFEDF1EA), inverseOnSurface = Color(0xFF10201A), inversePrimary = Color(0xFF1B4A3B),
)

/** Colours with a meaning: green is private, amber means look here. They stay the same whatever the wallpaper is. */
class Signs(val private: Color, val look: Color, val lookWash: Color, val onLookWash: Color)
private val lightSigns = Signs(Color(0xFF0B6B4F), Color(0xFF994600), Color(0xFFFBE8D6), Color(0xFF10201A))
private val darkSigns = Signs(Color(0xFF74CFA9), Color(0xFFFFA861), Color(0xFF332010), Color(0xFFEDF1EA))
val LocalSigns = staticCompositionLocalOf { lightSigns }

// Titles look engraved. The font has one weight, so nothing here may ask for bold. Everything else uses the phone's own font.
private val engraved = FontFamily(Font(R.font.marcellus))
private fun TextStyle.engraved() = copy(fontFamily = engraved, fontWeight = FontWeight.Normal)
private val type = Typography().run {
    copy(
        displaySmallEmphasized = displaySmallEmphasized.engraved(),
        headlineMediumEmphasized = headlineMediumEmphasized.engraved(), headlineSmall = headlineSmall.engraved(), titleLargeEmphasized = titleLargeEmphasized.engraved(),
    )
}

/** Android 12 was the first with colours from the wallpaper (Material You). */
val hasWallpaperColors = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

@Composable
fun Look(wallpaper: Boolean, content: @Composable () -> Unit) {
    val night = isSystemInDarkTheme()
    val context = LocalContext.current
    val colors = when {
        wallpaper && hasWallpaperColors -> if (night) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        else -> if (night) dark else light
    }
    CompositionLocalProvider(LocalSigns provides if (night) darkSigns else lightSigns) {
        MaterialExpressiveTheme(colors, MotionScheme.expressive(), typography = type, content = content)
    }
}
