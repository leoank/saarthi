package me.leoank.saarthi

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.AlignmentLine
import androidx.compose.ui.layout.LastBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.ParentDataModifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.max
import kotlin.math.roundToInt

/** The lines everything on a page stands on (docs/design, *Guides and distances*), from the
 *  left edge; [Right] is measured from the right one. Text begins at the margin; a line that has a
 *  sign stands in behind it. A screen puts its content in [Line] and [Lines], which know them, and
 *  names no guide itself. */
object Guide {
    val Margin = Step.Margin
    /** The centre of every sign, icon and wheel. */
    val Sign = Step.Sign
    /** Where text begins behind a sign. */
    val Text = Step.Text
    /** The centre of what is 40 wide in a sign's place, a machine's seal or the dial, and where text
     *  begins behind it. */
    val Broad = 40.dp
    val BroadText = 72.dp
    val Right = Step.Margin

    /** A letter's own space at its left and right: text hangs so far outside its guide, and what is
     *  drawn beside text on a guide stands in by as much. */
    val Bearing = 1.dp

    /** The width of the signs' column: to where text is set. */
    val Signs = Text - Bearing

    /** From a baseline up to the middle of its capitals, where a sign beside it has its centre.
     *  Of the text, so it grows with it. */
    internal val Middle = 5.sp

    /** From the top of a line of text to its baseline, and on to its foot. */
    val Above = 15.dp
    val Below = 5.dp
}

/** How much larger the system has text than it was drawn; what stands with text grows with it. */
val grown: Float
    @Composable get() = with(LocalDensity.current) { grown() }

fun Density.grown(): Float = max(1f, 14.sp.toPx() / 14.dp.toPx())

/** For the one line at a page's foot, which has no other to go on in: its text grows with the
 *  system's up to 1.3, where its words still stand beside one another. */
@Composable
fun FootLine(content: @Composable () -> Unit) {
    val d = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(d.density, d.fontScale.coerceAtMost(1.3f)), content = content)
}

/** Lines of text one under the other, each so far from the one before as its [step] says, from
 *  baseline to baseline; the first from the top edge, and the bottom edge [foot] under the last
 *  baseline. The distances are the design's at its size of text: with text enlarged by the
 *  system they grow with it, and a line that wraps moves what is under it down. With [hang] the
 *  lines belong to one that has a sign, or may have one, and all begin where its text does. */
@Composable
fun Lines(modifier: Modifier = Modifier, foot: Dp = Guide.Below, hang: Boolean = false, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalHang provides hang) { Stacked(modifier, foot, content) }

/** Whether a line without a sign stands under one that has it, and begins where that one's text does. */
private val LocalHang = compositionLocalOf { false }

@Composable
private fun Stacked(modifier: Modifier, foot: Dp, content: @Composable () -> Unit) {
    Layout(content, modifier) { children, constraints -> traced("lines") {
        val grown = grown()
        // Kept as fractions of a pixel, so that nothing drifts from line to line.
        var last = 0f
        val placed = children.map { child ->
            val p = child.measure(constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity))
            val first = p[FirstBaseline].takeIf { it != AlignmentLine.Unspecified } ?: p.height
            val end = p[LastBaseline].takeIf { it != AlignmentLine.Unspecified } ?: p.height
            val at = last + ((child.parentData as? Distance)?.dp ?: 20.dp).toPx() * grown
            last = at + end - first
            Triple(p, (at - first).roundToInt(), p.width)
        }
        val width = if (constraints.hasBoundedWidth) constraints.maxWidth else placed.maxOfOrNull { it.third } ?: 0
        layout(width, (last + foot.toPx() * grown).roundToInt().coerceAtLeast(constraints.minHeight)) {
            for ((p, y) in placed) p.placeRelative(0, y)
        }
    } }
}

/** How far a line in [Lines] is from the one before it. */
fun Modifier.step(d: Dp): Modifier = then(Distance(d))

/** What is no line of text, a photo, among [Lines]: its [step] is from the baseline before to its
 *  top, and the next one's from its foot. */
fun Modifier.block(): Modifier = layout { m, c ->
    val p = m.measure(c)
    layout(p.width, p.height, mapOf(FirstBaseline to 0, LastBaseline to p.height)) { p.placeRelative(0, 0) }
}

private class Distance(val dp: Dp) : ParentDataModifier {
    override fun Density.modifyParentData(parentData: Any?) = this@Distance
}

/** One line on the guides: a sign with its centre on the signs' line and in the middle of the
 *  capitals, what it says behind it or, without one, from the margin, and what ends at the right
 *  edge. A [broad] one leaves the room of a seal or a dial in the sign's place. */
@Composable
fun Line(
    modifier: Modifier = Modifier,
    broad: Boolean = false,
    sign: (@Composable () -> Unit)? = null,
    end: (@Composable () -> Unit)? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val middle = with(LocalDensity.current) { Guide.Middle.roundToPx() }
    Row(modifier.fillMaxWidth().padding(end = Guide.Right - Guide.Bearing)) {
        val text = if (broad) Guide.BroadText else if (sign != null || LocalHang.current) Guide.Text else Guide.Margin
        Box(Modifier.width(text - Guide.Bearing).alignBy { it.measuredHeight / 2 + middle }) {
            if (sign != null) Box(Modifier.centredOn(if (broad) Guide.Broad else Guide.Sign)) { sign() }
        }
        Box(Modifier.weight(1f).alignByBaseline(), content = content)
        if (end != null) Box(Modifier.padding(start = 8.dp).alignByBaseline()) { end() }
    }
}

/** A line that ends in buttons. They are 48 high, take no more room than the line, and reach to the
 *  screen's edge; with a content of several lines they stand on its last. */
@Composable
fun ButtonLine(modifier: Modifier = Modifier, sign: (@Composable () -> Unit)?, buttons: @Composable () -> Unit, content: @Composable BoxScope.() -> Unit) {
    val middle = with(LocalDensity.current) { Guide.Middle.roundToPx() }
    Row(modifier.fillMaxWidth()) {
        if (sign == null) Spacer(Modifier.width(Guide.Margin - Guide.Bearing))
        else Box(Modifier.width(Guide.Signs).alignBy { it.measuredHeight / 2 + middle }.centredOn(Guide.Sign)) { sign() }
        Box(Modifier.weight(1f).alignByBaseline(), content = content)
        Box(Modifier.align(Alignment.Bottom).lineHigh()) { buttons() }
    }
}

/** What is 48 high, taking the room of a line of text and with its middle in the middle of the
 *  line's capitals. */
fun Modifier.lineHigh(): Modifier = layout { m, c ->
    val p = m.measure(c.copy(minHeight = 0, maxHeight = 48.dp.roundToPx()))
    val line = 20.sp.roundToPx()
    layout(p.width, line) { p.placeRelative(0, line / 2 - p.height / 2) }
}

/** Centred on a line so far from the left edge, whatever its width. */
fun Modifier.centredOn(x: Dp): Modifier = layout { measurable, constraints ->
    val p = measurable.measure(Constraints(maxHeight = constraints.maxHeight))
    layout(constraints.maxWidth, p.height) { p.placeRelative((x.toPx() - p.width / 2f).roundToInt(), 0) }
}

/** Beside text in a row: its centre in the middle of the capitals. */
@Composable
fun Modifier.beside(): Modifier {
    val middle = with(LocalDensity.current) { Guide.Middle.roundToPx() }
    return layout { measurable, constraints ->
        val p = measurable.measure(constraints)
        layout(p.width, p.height, mapOf(FirstBaseline to p.height / 2 + middle, LastBaseline to p.height / 2 + middle)) { p.placeRelative(0, 0) }
    }
}

/** Text in the design's face: a line unless [lines] allows more. Unwrapped it is cut and has no
 *  ellipsis: with one Compose shows the first line of several and nothing else. */
@Composable
fun Words(
    text: AnnotatedString,
    modifier: Modifier = Modifier,
    color: Color = paint.text,
    style: TextStyle = Type.Text,
    lines: Int = 1,
    wrap: Boolean = true,
) = Text(text, modifier, color, style = style, maxLines = lines, softWrap = wrap, overflow = if (wrap) TextOverflow.Ellipsis else TextOverflow.Clip)

/** A path on one line. What does not fit goes from its start, as its end tells it from another. */
@Composable
fun PathEnd(path: String, modifier: Modifier = Modifier, color: Color = paint.text) =
    Text(path, modifier, color, style = Type.Text, maxLines = 1, overflow = TextOverflow.StartEllipsis)

@Composable
fun Words(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = paint.text,
    strong: Boolean = false,
    lines: Int = 1,
    wrap: Boolean = true,
) = Words(AnnotatedString(text), modifier, color, if (strong) Type.Strong else Type.Text, lines, wrap)

/** What can be touched: it lies on `surface` while it is pressed, and nothing else moves.
 *  [label] says to a screen reader what a tap does. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
fun Modifier.press(label: String? = null, enabled: Boolean = true, role: Role? = Role.Button, onHold: (() -> Unit)? = null, onClick: () -> Unit): Modifier = composed {
    val touches = remember { MutableInteractionSource() }
    val pressed by touches.collectIsPressedAsState()
    val under = paint.surface
    drawBehind { if (pressed) drawRect(under) }
        .combinedClickable(touches, indication = null, enabled = enabled, onClickLabel = label, role = role, onLongClick = onHold, onClick = onClick)
}

/** [press] that reaches to 48 by 48 round what is drawn, or [below] it where something else is over it. What is drawn takes no more
 *  room and stands where it stood. */
fun Modifier.reach(label: String? = null, enabled: Boolean = true, role: Role? = Role.Button, below: Boolean = false, onClick: () -> Unit): Modifier {
    val drawn = IntArray(2)
    return layout { m, c ->
        val p = m.measure(c.copy(minHeight = 0, maxHeight = Constraints.Infinity))
        layout(drawn[0], drawn[1]) { p.place((drawn[0] - p.width) / 2, if (below) 0 else (drawn[1] - p.height) / 2) }
    }.press(label, enabled, role, onClick = onClick).layout { m, c ->
        val p = m.measure(c)
        drawn[0] = p.width
        drawn[1] = p.height
        val least = 48.dp.roundToPx()
        layout(max(p.width, least), max(p.height, least)) { p.place((max(p.width, least) - p.width) / 2, if (below) 0 else (max(p.height, least) - p.height) / 2) }
    }
}

/** A hairline from margin to margin, in the middle of whose dp it lies. */
@Composable
fun Hairline(modifier: Modifier = Modifier, color: Color = paint.rule) {
    Box(modifier.fillMaxWidth().padding(horizontal = Guide.Margin).then(Modifier.hairline(color)))
}

private fun Modifier.hairline(color: Color) = this
    .layout { m, c -> m.measure(c.copy(minHeight = 1.dp.roundToPx(), maxHeight = 1.dp.roundToPx())).let { p -> layout(p.width, p.height) { p.place(0, 0) } } }
    .drawBehind { drawRect(color) }
