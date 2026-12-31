package aidirectio.aid

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The mark of AIDirectio: a villa with a lit door. `awake`: its light breathes while the AI at home works. */
@Composable
fun House(size: Dp, color: Color, awake: Boolean = false) {
    // Only while something is awaited: an endless animation keeps the phone busy.
    val light = if (awake) rememberInfiniteTransition(label = "light").animateFloat(0.7f, 1.4f, infiniteRepeatable(tween(1300), RepeatMode.Reverse), "light") else remember { mutableFloatStateOf(1f) }
    val now by light
    val walls = remember(size) { PathParser().parsePathString(if (size < 64.dp) SMALL else VILLA).toPath().apply { fillType = PathFillType.EvenOdd } }
    val door = remember(size) { PathParser().parsePathString(if (size < 64.dp) SMALL_DOOR else DOOR).toPath() }
    Canvas(Modifier.size(size)) {
        val u = this.size.width / 64
        val middle = Offset(32 * u, 43 * u)
        drawCircle(Brush.radialGradient(listOf(color.copy(alpha = 0.45f), Color.Transparent), middle, 19 * u * now), 19 * u * now, middle)
        scale(u, u, Offset.Zero) {
            drawPath(walls, color)
            drawPath(door, color)
        }
    }
}
