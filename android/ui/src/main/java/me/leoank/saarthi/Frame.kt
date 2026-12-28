package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.graphics.Color
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.draw.CacheDrawScope
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.CompositingStrategy
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.roundToInt

/** Half a border's height, from its line to where the page begins. */
private val HALF = 6.dp
/** From a border's end to the screen's edge: the tile stands at 8 and the leaves begin at 16. */
private val ENDS = 16.dp

/** How far a border's corners reach into the page. */
private val CORNER = 32.dp

/** Where the crimson leaf is in the upper border: a session puts the place in its conversation
 *  here, 0 the beginning and 1 the end, read only as the border is drawn; null for none. */
class Whereabouts {
    var at by mutableStateOf<(() -> Float)?>(null)
    /** What stands on the lower border from edge to edge ([stands]). */
    internal val feet = mutableStateMapOf<Any, Foot>()
}

/** A pane's left and right edge, in the window's pixels, and the colour of its sides. */
internal class Foot(val left: Float, val right: Float, val color: Color)

val LocalWhereabouts = staticCompositionLocalOf { Whereabouts() }

/** What the lowest line of a page that has no tabs does with a finger's swipe: the shell's, whose
 *  tabs have it elsewhere. */
val LocalFoot = staticCompositionLocalOf<Modifier> { Modifier }

/** How many leaves a border so wide has: whole ones, and an odd number to each of four tabs, so
 *  that one leaf is under a tab's middle; 36 on the drawing's 412 dp. */
internal fun leaves(width: Dp): Int {
    val each = floor((width - ENDS * 2) / 9.9.dp / 4).toInt().coerceAtLeast(3)
    return 4 * if (each % 2 == 0) each - 1 else each
}

/** The page's ground between its two borders (docs/design, *The phone*): a strip of shade at the
 *  head and foot, a border of leaves on each line with a tile and a short turn at its ends.
 *  The borders stay and the page moves between them. The head's line is at 40, or lower where
 *  the system's bar needs more. The foot steps aside while the keyboard is up. [lit] is the tab
 *  whose leaf is lit in a garland, between two while it passes, and [foot] what stands over the lower border. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Frame(lit: (() -> Float)?, place: Whereabouts = LocalWhereabouts.current, foot: (@Composable () -> Unit)? = null, content: @Composable () -> Unit) {
    val status = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bars = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val top = maxOf(40.dp, status + 8.dp)
    val typing = WindowInsets.isImeVisible
    val bottom = if (typing) 0.dp else maxOf(36.dp, bars + 8.dp)
    val s = shapes()
    val p = paint
    Box(Modifier.fillMaxSize()) {
        Column(
            Modifier
                .fillMaxSize()
                .drawWithCache {
                    val n = leaves(size.width.toDp())
                    val upper = strip(s, p, top.toPx(), n, down = true)
                    onDrawWithContent {
                        drawRect(p.shade)
                        drawRect(p.ground, Offset(0f, top.toPx()), Size(size.width, size.height - bottom.toPx() - top.toPx()))
                        drawContent()
                        with(upper) { draw(top.toPx(), place.at?.let { (it().coerceIn(0f, 1f) * (n - 1)).roundToInt().toFloat() }) }
                    }
                }
                .padding(top = top + HALF, bottom = if (typing) 0.dp else bottom + HALF),
        ) {
            Box(Modifier.weight(1f).fillMaxWidth().consumeWindowInsets(WindowInsets.statusBars).then(if (typing) Modifier else Modifier.consumeWindowInsets(WindowInsets.navigationBars))) { content() }
            // It stays there under the keyboard, without a place, and is not made anew each time that goes.
            if (foot != null) Box(Modifier.layout { m, c -> val p = m.measure(c); layout(p.width, if (typing) 0 else p.height) { if (!typing) p.place(0, 0) } }) { foot() }
        }
        // The lower border on a layer of its own: its light passes from tab to tab and the page is not drawn again.
        if (!typing) Spacer(
            Modifier.fillMaxWidth().height(bottom + CORNER).align(Alignment.BottomCenter).graphicsLayer().drawWithCache {
                val n = leaves(size.width.toDp())
                val y = size.height - bottom.toPx()
                val lower = strip(s, p, y, n, down = false, garland = true,
                    // Over the tabs a pane's sides end on their rule.
                    feet = if (foot != null) emptyList() else place.feet.values.flatMap { f -> listOf(f.left + 8.dp.toPx() to f.color, f.right - 8.dp.toPx() to f.color) })
                onDrawBehind { with(lower) { draw(y, lit?.let { n / 4 * it() + n / 8 }) } }
            },
        )
    }
}

/** A border that is drawn once and laid down as a picture in every frame after that, until its light is on another
 *  leaf: its leaves are some two hundred paths, and there are up to four borders on a page. */
internal class Strip(private val picture: GraphicsLayer, private val size: IntSize, private val line: Float, private val border: DrawScope.(y: Float, lit: Float?) -> Unit) {
    private var lit: Float? = Float.NaN
    fun DrawScope.draw(y: Float, lit: Float? = null, strength: Float = 1f) {
        // Between two leaves it is another in each frame.
        if (lit != null && lit % 1f != 0f) return border(y, lit)
        if (this@Strip.lit != lit) {
            this@Strip.lit = lit
            picture.record(Density(density, fontScale), layoutDirection, this@Strip.size) { border(line, lit) }
        }
        if (strength == 0f) return
        picture.alpha = strength
        translate(top = y - line) { drawLayer(picture) }
    }
}

/** The strip of a border that stands on the line [y], or comes to stand there: the picture keeps that line's part of a pixel. */
internal fun CacheDrawScope.strip(s: Shapes, p: Palette, y: Float, n: Int, down: Boolean, garland: Boolean = false, feet: List<Pair<Float, Color>> = emptyList()): Strip {
    val (short, long) = ceil(8.dp.toPx()) to ceil(CORNER.toPx())
    return Strip(
        obtainGraphicsLayer().apply { compositingStrategy = CompositingStrategy.Offscreen },
        IntSize(ceil(size.width).toInt(), (short + long).toInt() + 1), (if (down) short else long) + y - floor(y),
    ) { at, lit -> border(s, p, at, n, lit, down, garland, feet) }
}

/** One border on the line [y]: leaves head to tail with a dot at each joint, in the theme's
 *  seven colours; the tiles; and the corners, which turn inward for two leaves and end. The leaves
 *  stay where they are: what is [lit] is their light, which may be between two of them. In a
 *  [garland] the three beside it have some of it. Where a pane's side comes down on it, at one of the
 *  [feet], a tile in the side's colour takes it up and no corner turns inward. */
internal fun DrawScope.border(s: Shapes, p: Palette, y: Float, n: Int, lit: Float?, down: Boolean, garland: Boolean = false, feet: List<Pair<Float, Color>> = emptyList()) {
    val one = 1.dp.toPx()
    val left = ENDS.toPx()
    val pitch = (size.width - 2 * left) / n
    // How far a leaf is from the light.
    fun off(i: Int) = if (lit != null) abs(i - lit) else n.toFloat()
    val near = if (garland) 4f else 1f
    for (i in 0 until n) {
        val d = off(i)
        val at = Offset(left + pitch * (i + 0.5f), y)
        val own = p.leaves[i % 7]
        val (high, color) = if (!garland || d >= 4) 9.4f to own else (if (d < 1) 15f - 2.6f * d else 13.6f - 1.2f * d) to lerp(own, p.textSoft, 1.2f - 0.3f * d.coerceAtLeast(1f))
        if (d > 0) leaf(s, at, high * one, color, rib = p.ground)
        if (d < 1) {
            val k = 1 - d
            leaf(s, at, (if (garland) high else 14f) * one, p.place.copy(alpha = k), edge = p.placeEdge.copy(alpha = k), veins = p.placeVein.copy(alpha = k))
        }
    }
    for (i in 0..n) if (off(i) >= near && off(i - 1) >= near) {
        drawCircle(p.leaves[0], 0.9f * one, Offset((left + pitch * i).coerceIn(left + 0.9f * one, size.width - left - 0.9f * one), y))
    }
    val ends = listOf(8 * one, size.width - 8 * one)
    fun foot(x: Float) = feet.firstOrNull { abs(it.first - x) < 2 * one }
    for (x in ends + feet.map { it.first }.filter { x -> ends.none { abs(it - x) < 2 * one } }) {
        val side = foot(x)?.second
        drawRect(p.ground, Offset(x - 5.5f * one, y - 5.5f * one), Size(11 * one, 11 * one))
        drawRect(side ?: p.ruleStrong, Offset(x - 5.5f * one, y - 5.5f * one), Size(11 * one, 11 * one), style = Stroke(one))
        val d = 3.2f * one
        drawPath(androidx.compose.ui.graphics.Path().apply { moveTo(x, y - d); lineTo(x + d, y); lineTo(x, y + d); lineTo(x - d, y); close() }, p.corner)
        if (side != null) continue
        // The turn: from the tile inward.
        val k = if (down) one else -one
        val turn = if (down) 0f else 180f
        leaf(s, Offset(x, y + 12.6f * k), 9.4f * one, p.leaves[0], rib = p.ground, turn = turn)
        leaf(s, Offset(x, y + 21.6f * k), 7f * one, p.leaves[1], rib = p.ground, turn = turn)
        drawCircle(p.leaves[0], 0.9f * one, Offset(x, y + 27.4f * k))
    }
}
