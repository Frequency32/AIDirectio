package aiditer.aid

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

/** The mark of AIDIter: a gate, and a path that winds through it to the light. `awake`: the light breathes while the AI at home works. */
@Composable
fun Gate(size: Dp, color: Color, awake: Boolean = false) {
    // Only while something is awaited: an endless animation keeps the phone busy.
    val light = if (awake) rememberInfiniteTransition(label = "light").animateFloat(0.7f, 1.4f, infiniteRepeatable(tween(1300), RepeatMode.Reverse), "light") else remember { mutableFloatStateOf(1f) }
    val now by light
    val small = size < 64.dp
    val walls = remember(small) { shape(if (small) SMALL_GATE else GATE) }
    val way = remember(small) { shape(if (small) SMALL_PATH + SMALL_LIGHT else PATH + LIGHT) }
    Canvas(Modifier.size(size)) {
        val u = this.size.width / 64
        val middle = Offset(32 * u, 35 * u)
        drawCircle(Brush.radialGradient(listOf(color.copy(alpha = 0.45f), Color.Transparent), middle, 17 * u * now), 17 * u * now, middle)
        scale(u, u, Offset.Zero) {
            // Paler, so that the path stands out.
            drawPath(walls, color, alpha = 0.72f)
            drawPath(way, color)
        }
    }
}

private fun shape(text: String) = PathParser().parsePathString(text).toPath().apply { fillType = PathFillType.EvenOdd }
