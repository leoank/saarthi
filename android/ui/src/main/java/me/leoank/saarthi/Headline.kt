package me.leoank.saarthi

import android.content.Context
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.RowScope
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asComposePath
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import me.leoank.saarthi.ui.R
import kotlin.math.roundToInt

/** A pane's name in both languages (docs/design, *The words*). */
enum class Pane(val hindi: String, val english: String) {
    NeedsYou("आज्ञा", "needs you"),
    Failed("विघ्न", "failed"),
    Working("कार्यरत", "working"),
    Waits("प्रतीक्षा", "waits for its turn"),
    Ready("परिणाम", "ready"),
    AllQuiet("विश्राम", "all quiet"),
    NewSession("नव सत्र", "new session"),
    NewProject("नव परियोजना", "new project"),
    NewShell("नव टर्मिनल", "new shell"),
    Search("खोज", "search every session"),
    SearchSettings("खोज", "search settings"),
    Prompt("निर्देश", "your prompt"),
    Asks("प्रश्न", "a question"),
    Mode("अनुमति", "permission mode"),
    Model("बुद्धि", "model"),
    Effort("प्रयास", "effort"),
    Window("अवधि", "5 hours"),
    Machines("यंत्र", "machines"),
    Apps("अनुप्रयोग", "apps"),
    Load("भार", "load"),
    Sessions("सत्र", "sessions"),
    Shells("टर्मिनल", "shells"),
    Agents("दल", "agents"),
    RunsWith("विन्यास", "runs with"),
    Trust("विश्वास", "trust this folder?"),
    History("इतिहास", "history"),
    Usage("उपयोग", "usage"),
    Notebooks("पुस्तिका", "notebooks"),
    Hubs("केंद्र", "hubs"),
    Accounts("कोष", "accounts"),
    Look("रूप", "look"),
    Notices("सूचना", "notifications"),
    About("परिचय", "about"),
}

/** How high Anek's headline stands over the baseline, in ems: the word is as large as it takes for
 *  that to be the rule. From the distance and not from a size of its own, as the system enlarges a
 *  large letter less than a small one. */
private const val HEADLINE = 0.638f

/** A Hindi word as its outline: shaped and joined by the phone's own text engine from Anek
 *  Devanagari, and drawn as a path, so that where its ink begins and ends is known to the pixel.
 *  A text's box would not say. */
internal class Hindi private constructor(context: Context, word: String, size: Float, wide: Int) {
    val path: Path
    /** What is drawn of it, its baseline at 0. */
    val ink: Rect

    init {
        val pen = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG or android.graphics.Paint.LINEAR_TEXT_FLAG)
        pen.typeface = face ?: context.resources.getFont(R.font.anek_devanagari).also { face = it }
        pen.fontVariationSettings = "'wght' 600, 'wdth' $wide"
        pen.textSize = size
        pen.textLocale = java.util.Locale.forLanguageTag("hi")
        val outline = android.graphics.Path()
        pen.getTextPath(word, 0, word.length, 0f, 0f, outline)
        val b = RectF()
        @Suppress("DEPRECATION")
        outline.computeBounds(b, true)
        path = outline.asComposePath()
        ink = Rect(b.left, b.top, b.right, b.bottom)
    }

    companion object {
        private var face: Typeface? = null
        private val cut = HashMap<Triple<String, Float, Int>, Hindi>()

        /** Cut once: the outline of a word takes the third of a frame, and there are some thirty words. */
        @Synchronized fun of(context: Context, word: String, size: Float, wide: Int) = cut.getOrPut(Triple(word, size, wide)) { Hindi(context, word, size, wide) }

        /** Those of a page's headline and of a line, at the size that this phone has them. */
        fun ahead(context: Context) = with(Density(context)) {
            for (p in Pane.entries) { of(context, p.hindi, 20.sp.toPx() / HEADLINE, 92); of(context, p.hindi, Style.HindiLine.fontSize.toPx(), 90) }
        }
    }
}

@Composable
internal fun hindi(word: String, size: Float, wide: Int = 92): Hindi {
    val context = LocalContext.current
    return remember(word, size, wide) { Hindi.of(context, word, size, wide) }
}

/** The line a pane hangs from (docs/design, *The headline*): the Hindi word's own headline is
 *  the pane's rule. The rule stops where the word's ink begins and goes on where it ends; it
 *  never runs behind the word, where it would close the gap in a भ, a थ or a ध and make another
 *  letter of it. Word, English and [note] stand on one baseline 20 under the rule; the note is
 *  the pane's count, in the state's colour, or a fact, which is quiet. Its top edge is the rule:
 *  the vowel signs reach above it, so nothing else may stand there. */
@Composable
fun Headline(
    pane: Pane,
    modifier: Modifier = Modifier,
    note: String = "",
    count: Boolean = note.toIntOrNull() != null,
    english: String = pane.english,
    /** The pane under a conversation, whose upper edge is a border of its own ([rim]): the word stands in the line, as
     *  in the area over the tabs. Here too are the ways through the talk, [LocalWays]. */
    edge: Boolean = false,
    /** The room at its right end that something else takes. */
    taken: Dp = 0.dp,
    /** What it is about has something to be looked at, as a request has always. */
    asks: Boolean = pane == Pane.NeedsYou || pane == Pane.Asks,
    end: (@Composable () -> Unit)? = null,
) {
    val p = paint
    val color = when {
        asks -> p.attention
        pane == Pane.Working -> p.run
        pane == Pane.Failed -> p.bad
        else -> p.textSoft
    }
    val rule = when {
        asks -> p.attentionRule
        else -> p.rule
    }
    if (edge) return Row(modifier.fillMaxWidth().semantics(mergeDescendants = true) { heading() }.padding(end = Guide.Right - Guide.Bearing).hung(27.sp)) {
        Spacer(Modifier.width(Guide.Margin - Guide.Bearing))
        // With large letters there is no room for the English beside the Hindi and what is at the end.
        val alone = LocalHindi.current && enlarged && taken > 0.dp
        if (LocalHindi.current) HindiInLine(pane.hindi, color, Modifier.padding(start = Guide.Bearing, end = 11.dp).alignByBaseline().then(if (alone) Modifier.semantics { contentDescription = english } else Modifier))
        if (alone) Spacer(Modifier.weight(1f)) else Words(english, Modifier.weight(1f).alignByBaseline(), strong = true)
        val ways = LocalWays.current
        // Where there is little room, on from there is the end.
        if (ways != null) Box(Modifier.alignByBaseline().padding(end = taken)) {
            WaysThrough(ways, next = taken == 0.dp && !(enlarged && LocalNarrow.current))
        } else if (taken > 0.dp) Spacer(Modifier.width(taken))
        else if (note.isNotEmpty()) Words(note, Modifier.padding(start = 8.dp).alignByBaseline(), color = if (count) color else p.textDim, strong = count)
    }
    val density = LocalDensity.current
    val under = with(density) { 20.sp.toPx() }
    val word = if (LocalHindi.current) hindi(pane.hindi, under / HEADLINE) else null
    val after = word?.let { with(density) { (it.ink.width).toDp() } + 12.dp } ?: 0.dp
    Row(
        modifier
            .fillMaxWidth()
            .semantics(mergeDescendants = true) { heading() }
            .drawBehind {
                val text = Guide.Margin.toPx()
                val left = Guide.Margin.toPx()
                val right = size.width - Guide.Right.toPx()
                val thick = 1.dp.toPx()
                fun rule(from: Float, to: Float) = drawRect(rule, Offset(from, 0f), Size(to - from, thick))
                if (word == null) rule(left, right) else rule(text + word.ink.width, right)
                if (word != null) {
                    translate(text - word.ink.left, under) { drawPath(word.path, color) }
                }
            }
            .padding(end = Guide.Right - Guide.Bearing)
            .hung(20.sp),
    ) {
        Spacer(Modifier.width(Guide.Margin + after - Guide.Bearing))
        Words(english, Modifier.weight(1f).alignByBaseline(), strong = true)
        if (note.isNotEmpty()) Words(note, Modifier.padding(start = 8.dp).alignByBaseline(), color = if (count) color else p.textDim, strong = count)
        if (end != null) androidx.compose.foundation.layout.Box(Modifier.alignByBaseline()) { end() }
    }
}

@Composable
private fun RowScope.Way(glyph: String, label: String, up: Boolean = false, last: Boolean = false, go: () -> Unit) =
    Glyph(glyph, paint.text, Modifier.alignByBaseline().semantics { contentDescription = label }.press(onClick = go).padding(start = 14.dp, end = if (last) Guide.Bearing else 13.dp, top = 14.dp, bottom = 14.dp).beside().rotate(if (up) 180f else 0f))

/** The ways as they stand at a line's end. */
@Composable
fun WaysThrough(ways: Ways, next: Boolean = true) = Row {
    Way("down", "The prompt before", up = true, go = ways.before)
    if (next) Way("down", "The next prompt", go = ways.next)
    Way("end", "The end", last = true, go = ways.end)
}

/** The ways through a conversation: to the prompt before, to the next one, and to the end. */
class Ways(val before: () -> Unit, val next: () -> Unit, val end: () -> Unit)

/** They are there while the person is away from the end. They stand in the headline of the pane under the
 *  talk, where the thumb is, and in place of its note: a strip of their own between the two hid where one
 *  ended and the other began, and a button over the talk lies on what one reads. */
val LocalWays = compositionLocalOf<Ways?> { null }

/** The pane under a conversation: a strip of shade and a border like the page's own part it from the talk, whose text is
 *  cut at the strip. In the colours of what waits when it [asks]. */
@Composable
fun Modifier.rim(asks: Boolean): Modifier {
    val p = paint
    val s = shapes()
    val q = if (asks) p.copy(leaves = p.leaves.map { lerp(it, p.attention, 0.62f) }, corner = p.attention, ruleStrong = edgeOf(p)) else p
    return drawWithCache {
        val upper = strip(s, q, RIM.toPx(), leaves(size.width.toDp()), down = true)
        onDrawBehind {
            drawRect(p.shade, size = Size(size.width, RIM.toPx()))
            drawRect(p.ground, Offset(0f, RIM.toPx()), Size(size.width, size.height - RIM.toPx()))
            with(upper) { draw(RIM.toPx()) }
        }
    }.padding(top = RIM)
}

private fun edgeOf(p: Palette): Color = if (p.light) p.attention else p.attentionRule

/** How far down a border of its own lies on what comes up over the page. */
internal val RIM = 14.dp

/** Stands on the page's lower border: its corners' tiles are in this [color], and no leaves turn up there. */
@Composable
fun Modifier.stands(color: Color): Modifier {
    val whereabouts = LocalWhereabouts.current
    val me = remember { Any() }
    DisposableEffect(me) { onDispose { whereabouts.feet.remove(me) } }
    return onGloballyPositioned {
        val x = it.positionInRoot().x
        whereabouts.feet[me] = Foot(x, x + it.size.width, color)
    }
}

/** Its first baseline so far under the top edge, and the line's own foot under it. */
internal fun Modifier.hung(under: androidx.compose.ui.unit.TextUnit): Modifier = layout { measurable, constraints ->
    val p = measurable.measure(constraints)
    layout(p.width, (under.toPx() + 5.sp.toPx()).roundToInt()) { p.placeRelative(0, (under.toPx() - p[FirstBaseline]).roundToInt()) }
}

/** A Hindi word in a line of text, its feet on the baseline: the new session's. */
@Composable
internal fun HindiInLine(word: String, color: Color, modifier: Modifier = Modifier) {
    val density = LocalDensity.current
    val h = hindi(word, with(density) { Style.HindiLine.fontSize.toPx() }, wide = 90)
    val width: Dp = with(density) { h.ink.width.toDp() }
    val up = with(density) { 15.sp.roundToPx() }
    Spacer(
        modifier
            .width(width)
            .layout { m, c -> m.measure(c).let { p -> layout(p.width, up, mapOf(FirstBaseline to up)) { p.placeRelative(0, 0) } } }
            .drawBehind { translate(-h.ink.left, up.toFloat()) { drawPath(h.path, color) } },
    )
}
