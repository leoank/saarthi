package me.leoank.saarthi

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp

/** A measure over time (docs/design, *Charts*): one line, dots under it on the braille pitch, and
 *  a hairline for nought. [values] by their time, up to [max]; pink only when it says that
 *  something is wrong. One too low for dots is the line alone. */
@Composable
fun Chart(all: () -> List<Pair<Long, Double>>, max: Double, modifier: Modifier, bad: Boolean = false) {
    val p = paint
    val color = if (bad) p.bad else p.run
    val dot = if (bad) p.badDot else p.runDot
    Canvas(modifier) { traced("chart") {
        val values = all()
        val one = 1.dp.toPx()
        val t0 = values.firstOrNull()?.first ?: 0L
        val span = ((values.lastOrNull()?.first ?: 0L) - t0).coerceAtLeast(1L).toFloat()
        fun x(t: Long) = (t - t0) / span * size.width
        fun y(v: Double) = size.height - one - (v / max).coerceIn(0.0, 1.0).toFloat() * (size.height - 3 * one)
        if (values.size > 1) {
            if (size.height >= 24 * one) {
                val n = (size.width / (8.4f * one)).toInt()
                var i = 0
                for (k in 0 until n) {
                    val at = (k + 0.5f) * size.width / n
                    while (i < values.size - 1 && x(values[i + 1].first) <= at) i++
                    var down = size.height - 4 * one
                    while (down > y(values[i].second) + 3 * one) {
                        drawCircle(dot, 0.7f * one, Offset(at, down))
                        down -= 5 * one
                    }
                }
            }
            val line = Path()
            values.forEachIndexed { k, (t, v) -> if (k == 0) line.moveTo(x(t), y(v)) else line.lineTo(x(t), y(v)) }
            drawPath(line, color, style = Stroke(1.5f * one, join = StrokeJoin.Round))
        }
        drawLine(p.ruleStrong, Offset(0f, size.height - one / 2), Offset(size.width, size.height - one / 2), one)
    } }
}
