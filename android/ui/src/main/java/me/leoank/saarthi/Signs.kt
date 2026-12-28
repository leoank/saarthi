package me.leoank.saarthi

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import kotlinx.coroutines.flow.collectLatest
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import android.os.SystemClock
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.FloatState
import androidx.compose.ui.MotionDurationScale
import kotlin.math.roundToInt
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.derivedStateOf
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay

/** What a sign says (docs/design, *The parts*): each has a form of its own, so that it is told
 *  without its colour. */
enum class Sign(val said: String) { NeedsYou("needs you"), Works("works"), Waits("waits for its turn"), Ready("ready"), Failed("failed"), Here("chosen") }

/** A state's sign, 16 dp: a full leaf waits for the person, the wheel turns while an agent works,
 *  three lines are a queue it stands in, an open leaf is ready, a cross has failed; the crimson leaf is the person's own place. A leaf's tip
 *  is at what it marks: with [back] it stands at a line's right end and points to the left. */
@Composable
fun SignMark(sign: Sign, modifier: Modifier = Modifier, back: Boolean = false) {
    val s = shapes()
    val p = paint
    if (sign == Sign.Works) {
        Wheel(17.dp, p.runBright, modifier.semantics { contentDescription = sign.said }, turning = true)
        return
    }
    if (sign == Sign.Waits) return Box(modifier.semantics { contentDescription = sign.said }) { GlyphSign("queue") }
    Canvas(modifier.semantics { contentDescription = sign.said }.size(16.dp)) {
        when (sign) {
            Sign.NeedsYou -> leaf(s, center, 16.5.dp.toPx(), p.attention, edge = p.attentionEdge, veins = p.attentionVein)
            Sign.Here -> leaf(s, center, 16.5.dp.toPx(), p.place, edge = p.placeEdge, veins = p.placeVein, turn = if (back) 90f else -90f)
            Sign.Ready -> leaf(s, center, 16.dp.toPx(), null, edge = p.textSoft, edgeWidth = 0.08f)
            Sign.Failed -> {
                val r = 4.6.dp.toPx()
                for (k in listOf(1f, -1f)) drawLine(p.bad, center + Offset(-r, -r * k), center + Offset(r, r * k), 2.4.dp.toPx())
            }
            Sign.Works, Sign.Waits -> {}
        }
    }
}

/** Konark's wheel in the drawing made for its size, never one drawing scaled; [turning] once in
 *  eight seconds, and not at all when the system asks for no motion. It is drawn once: only its layer turns, by a twentieth of a second at
 *  a time, in which its rim goes less than a pixel, so that a page on which somebody works is not drawn sixty times a second. */
@Composable
fun Wheel(size: Dp, color: Color = paint.text, modifier: Modifier = Modifier, turning: Boolean = false) {
    val shape = shapes().wheel.getValue(if (size < 24.dp) 16 else 48)
    val turn = if (turning) turn() else null
    Canvas(modifier.size(size).graphicsLayer { rotationZ = turn?.floatValue ?: 0f; if (turning) compositingStrategy = CompositingStrategy.Offscreen }) {
        units(center, this.size.width / 100f) { shape(shape, color) }
    }
}

@Composable
private fun turn(): FloatState {
    val turn = remember { mutableFloatStateOf(0f) }
    val shown = LocalShown.current
    LaunchedEffect(Unit) {
        if (currentCoroutineContext()[MotionDurationScale]?.scaleFactor == 0f) return@LaunchedEffect
        snapshotFlow { shown.value }.collectLatest { seen ->
            while (seen) {
                // All that turn do so in the same frame.
                val now = SystemClock.uptimeMillis()
                turn.floatValue = now / STEP * STEP % 8000 * 360 / 8000f
                delay(STEP - now % STEP)
            }
        }
    }
    return turn
}

private const val STEP = 50L

/** The wheel whose rim fills clockwise from the top. It says one thing only: how much of an
 *  account's five hours is used. */
@Composable
fun Dial(used: Float, size: Dp, modifier: Modifier = Modifier) {
    val spokes = shapes().spokes
    val p = paint
    Canvas(modifier.size(size)) {
        val one = this.size.width / 100f
        units(center, one) { shape(spokes, p.text) }
        val rim = Stroke(6 * one)
        val at = Offset(3 * one, 3 * one)
        val round = Size(94 * one, 94 * one)
        drawArc(p.runDot, 0f, 360f, false, at, round, style = rim)
        drawArc(p.text, -90f, 360f * used.coerceIn(0f, 1f), false, at, round, style = rim)
    }
}

/** सारथी, cut like brick: the name, drawn and not typed. In a line its body has its middle where
 *  the capitals have theirs, so its feet stand 3 under the baseline. */
@Composable
fun Wordmark(modifier: Modifier = Modifier) {
    val s = shapes().saarthi
    val color = paint.text
    val box = s.box!!
    val one = 26.dp / box.height
    Canvas(
        modifier
            .layout { m, c ->
                val p = m.measure(c)
                layout(p.width, p.height, mapOf(FirstBaseline to 23.dp.roundToPx())) { p.placeRelative(0, 0) }
            }
            .size(one * box.width, 26.dp)
            .semantics { contentDescription = "saarthi" },
    ) {
        units(Offset.Zero, size.height / box.height, box.left, box.top) { drawPath(s.path, color) }
    }
}

/** An icon of the design's by name, drawn in a box of 16: one weight, round caps, no fill. Its
 *  width here is that of its ink, so it meets a guide with what is seen of it. */
@Composable
fun Glyph(name: String, color: Color = paint.textSoft, modifier: Modifier = Modifier) {
    val s = shapes().icons.getValue(name)
    val (left, right) = s.ink!!
    Canvas(modifier.size((right - left).dp, 16.dp)) {
        units(Offset(-left.dp.toPx(), 0f), 1.dp.toPx()) { shape(s, color) }
    }
}

/** An icon in the signs' column: there its box is centred and not its ink, as drawn. */
@Composable
fun GlyphSign(name: String, color: Color = paint.textSoft) {
    val s = shapes().icons.getValue(name)
    Canvas(Modifier.size(16.dp)) { units(Offset.Zero, 1.dp.toPx()) { shape(s, color) } }
}

/** An icon to touch, at the right end of a line: its ink ends [after] before the target's edge,
 *  and the target is 48 high however small the drawing is. */
@Composable
fun GlyphButton(name: String, label: String, color: Color = paint.textSoft, before: Dp = 15.dp, after: Dp = Guide.Right, enabled: Boolean = true, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(modifier.press(enabled = enabled, onClick = onClick).semantics { contentDescription = label }, contentAlignment = Alignment.CenterStart) {
        Row(Modifier.height(48.dp), verticalAlignment = Alignment.CenterVertically) {
            Spacer(Modifier.width(before))
            Glyph(name, color)
            Spacer(Modifier.width(after))
        }
    }
}

/** How hard a model thinks: five steps, those up to [level] lit (0 the first; -1 none). */
@Composable
fun Effort(level: Int, color: Color = paint.textSoft, modifier: Modifier = Modifier) {
    val off = paint.ruleStrong
    Canvas(modifier.size(22.dp, 16.dp)) {
        for (i in 0 until 5) {
            val x = (1 + i * 4.8f).dp.toPx()
            drawLine(if (i <= level) color else off, Offset(x, 14.dp.toPx()), Offset(x, (12 - i * 2.2f).dp.toPx()), 2.4.dp.toPx())
        }
    }
}

/** The sign of what may change it while one looks: it shuts, and the other one opens. */
@Composable
fun TurningSign(sign: Sign, was: Sign? = null) {
    // They stand in a row, and it goes from one to the next: halfway one is shut and the other is not open yet.
    val row = remember { arrayListOf(was ?: sign) }
    if (row.last() != sign) row += sign
    val way = remember { Way(0f, Tokens.Motion.Walk, 0.004f) }
    SideEffect { way.go(row.lastIndex.toFloat()) }
    way.Runs { if (row.size > 1) { row.subList(0, row.lastIndex).clear(); way.put(0f) } }
    val shown by remember { derivedStateOf { row[way.at.roundToInt().coerceIn(row.indices)] } }
    Box(Modifier.graphicsLayer { val open = 1 - 2 * abs(way.at - way.at.roundToInt()); val k = 0.2f + 0.8f * open; scaleX = k; scaleY = k; alpha = open }) { SignMark(shown) }
}

/** The arch with its light, 56 by 36, and the leaf in it: only where Claude asks, and once. Its
 *  middle is on the signs' line. */
@Composable
fun Niche() {
    val s = shapes()
    val p = paint
    Box(
        Modifier.size(36.dp, 56.dp).drawWithCache {
            val one = 1.dp.toPx()
            // The arch's own edge is at 58 of the page and its light goes on to 98.
            val dots = halftone(76f, 56f, 0.56f) { u, v ->
                Math.pow(maxOf(0.0, 1 - Math.abs(u - 0.18) * 1.9), 1.3) * (0.25 + 0.75 * Math.sin(Math.PI * v.coerceIn(0.0, 1.0)))
            }
            val inside = Path().apply {
                addPath(s.niche.path)
                lineTo(40f, 56f)
                lineTo(40f, 0f)
                close()
            }
            onDrawBehind {
                units(Offset(36 * one, 0f), one) {
                    drawContext.canvas.save()
                    drawContext.canvas.clipPath(inside)
                    for ((at, r) in dots) drawCircle(p.attentionWash, r, Offset(at.x - 36, at.y))
                    drawContext.canvas.restore()
                    line(s.niche.path, p.attentionRule, 1.2f)
                }
            }
        },
        contentAlignment = Alignment.Center,
    ) { val shut = LocalShut.current; SignMark(Sign.NeedsYou, Modifier.graphicsLayer { scaleX = 1 - 0.8f * shut(); alpha = 1 - shut() }) }
}

/** Tone made of dots on the braille pitch, two to a cell across and four down, as a terminal
 *  could say it: where each is and how wide. */
private fun halftone(w: Float, h: Float, most: Float, tone: (Double, Double) -> Double): List<Pair<Offset, Float>> {
    val dx = 8.4f / 2
    val dy = 20f / 4
    return (0 until (h / dy).toInt()).flatMap { j ->
        (0 until (w / dx).toInt()).mapNotNull { i ->
            val t = tone((i + 0.5) * dx / w, (j + 0.5) * dy / h)
            if (t <= 0.03) null else Offset(i * dx + dx / 2, j * dy + dy / 2) to (minOf(dx, dy) * most * Math.sqrt(minOf(t, 1.0))).toFloat()
        }
    }
}

/** The plan of a Nalanda monastery, its cells empty round a court: a screen with nothing on it. */
@Composable
fun Monastery(modifier: Modifier = Modifier) {
    val s = shapes()
    val p = paint
    Canvas(modifier.size(264.dp, 233.dp)) {
        units(Offset.Zero, 1.dp.toPx()) {
            for (l in s.monastery) shape(l, when (l.role) { "plan" -> p.plan; "plan-dot" -> p.planDot; "rule-strong" -> p.ruleStrong; else -> p.ground })
        }
    }
}
