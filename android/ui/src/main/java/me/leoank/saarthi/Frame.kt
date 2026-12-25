package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.floor
import kotlin.math.roundToInt

/** Half a border's height, from its line to where the page begins. */
private val HALF = 6.dp
/** From a border's end to the screen's edge: the tile stands at 8 and the leaves begin at 16. */
private val ENDS = 16.dp

/** Where the crimson leaf is in the upper border: a session puts the place in its conversation
 *  here, 0 the beginning and 1 the end, read only as the border is drawn; null for none. */
class Whereabouts { var at by mutableStateOf<(() -> Float)?>(null) }

val LocalWhereabouts = staticCompositionLocalOf { Whereabouts() }

/** What the lowest line of a page that has no tabs does with a finger's swipe: the shell's, whose
 *  tabs have it elsewhere. */
val LocalFoot = staticCompositionLocalOf<Modifier> { Modifier }

/** What the page's list or conversation ends at: a pane on a surface of its own, from edge to edge
 *  and down to the lower border, that begins with a [Headline] on its lit edge. Nothing of what
 *  scrolls comes nearer than [LEDGE], since the word's vowel signs stand over the edge. */
@Composable
fun Ledge(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val p = paint
    val down = if (LocalToBorder.current) HALF else 0.dp
    Column(modifier.fillMaxWidth().drawBehind { drawRect(p.surface, size = Size(size.width, size.height + down.toPx())) }) {
        OnSurface { content() }
    }
}

/** Content on `surface`: what is pressed or is code lies on another one here, and a sheet that is
 *  opened from it has the page's colours again ([LocalPageColors]). */
@Composable
internal fun OnSurface(content: @Composable () -> Unit) {
    val p = paint
    CompositionLocalProvider(LocalPageColors provides p, LocalPalette provides p.copy(ground = p.surface, surface = p.rule), content = content)
}

internal val LocalPageColors = compositionLocalOf<Palette?> { null }

val LEDGE = 12.dp

/** Whether the page goes down to the lower border, with nothing at its foot. */
private val LocalToBorder = compositionLocalOf { false }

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
 *  whose leaf is lit, and [foot] what stands over the lower border. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Frame(lit: Int?, place: Whereabouts = LocalWhereabouts.current, foot: (@Composable () -> Unit)? = null, content: @Composable () -> Unit) {
    val status = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bars = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val top = maxOf(40.dp, status + 8.dp)
    val typing = WindowInsets.isImeVisible
    val bottom = if (typing) 0.dp else maxOf(36.dp, bars + 8.dp)
    val s = shapes()
    val p = paint
    Column(
        Modifier
            .fillMaxSize()
            .drawWithCache {
                val n = leaves(size.width.toDp())
                onDrawWithContent {
                    drawRect(p.shade)
                    val foots = size.height - bottom.toPx()
                    drawRect(p.ground, Offset(0f, top.toPx()), Size(size.width, foots - top.toPx()))
                    drawContent()
                    border(s, p, top.toPx(), n, place.at?.let { (it().coerceIn(0f, 1f) * (n - 1)).roundToInt() }, down = true)
                    if (!typing) border(s, p, foots, n, lit?.let { n / 4 * it + n / 8 }, down = false)
                }
            }
            .padding(top = top + HALF, bottom = if (typing) 0.dp else bottom + HALF),
    ) {
        Box(Modifier.weight(1f).fillMaxWidth().consumeWindowInsets(WindowInsets.statusBars).then(if (typing) Modifier else Modifier.consumeWindowInsets(WindowInsets.navigationBars))) {
            CompositionLocalProvider(LocalToBorder provides (foot == null && !typing), content = content)
        }
        if (foot != null && !typing) foot()
    }
}

/** One border on the line [y]: leaves head to tail with a dot at each joint, in the theme's
 *  seven colours; the tiles; and the corners, which turn inward for two leaves and end. */
internal fun DrawScope.border(s: Shapes, p: Palette, y: Float, n: Int, lit: Int?, down: Boolean) {
    val one = 1.dp.toPx()
    val left = ENDS.toPx()
    val pitch = (size.width - 2 * left) / n
    for (i in 0 until n) if (i != lit) leaf(s, Offset(left + pitch * (i + 0.5f), y), 9.4f * one, p.leaves[i % 7], rib = p.ground)
    for (i in 0..n) if (lit == null || (i != lit && i != lit + 1)) {
        drawCircle(p.leaves[0], 0.9f * one, Offset((left + pitch * i).coerceIn(left + 0.9f * one, size.width - left - 0.9f * one), y))
    }
    if (lit != null) leaf(s, Offset(left + pitch * (lit + 0.5f), y), 14 * one, p.place, edge = p.placeEdge, veins = p.placeVein)
    for (x in listOf(8 * one, size.width - 8 * one)) {
        drawRect(p.ground, Offset(x - 5.5f * one, y - 5.5f * one), Size(11 * one, 11 * one))
        drawRect(p.ruleStrong, Offset(x - 5.5f * one, y - 5.5f * one), Size(11 * one, 11 * one), style = Stroke(one))
        val d = 3.2f * one
        drawPath(androidx.compose.ui.graphics.Path().apply { moveTo(x, y - d); lineTo(x + d, y); lineTo(x, y + d); lineTo(x - d, y); close() }, p.corner)
        // The turn: from the tile inward.
        val k = if (down) one else -one
        val turn = if (down) 0f else 180f
        leaf(s, Offset(x, y + 12.6f * k), 9.4f * one, p.leaves[0], rib = p.ground, turn = turn)
        leaf(s, Offset(x, y + 21.6f * k), 7f * one, p.leaves[1], rib = p.ground, turn = turn)
        drawCircle(p.leaves[0], 0.9f * one, Offset(x, y + 27.4f * k))
    }
}
