package me.leoank.saarthi

import android.content.Context
import android.graphics.RectF
import android.graphics.Typeface
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asComposePath
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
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
    Ready("परिणाम", "ready"),
    AllQuiet("विश्राम", "all quiet"),
    NewSession("नव सत्र", "new session"),
    NewProject("नव परियोजना", "new project"),
    NewShell("नव टर्मिनल", "new shell"),
    Search("खोज", "search every session"),
    Prompt("निर्देश", "your prompt"),
    Asks("प्रश्न", "Claude asks"),
    Mode("अनुमति", "permission mode"),
    Model("बुद्धि", "model"),
    Effort("प्रयास", "effort"),
    Window("अवधि", "5 hours"),
    Machines("यंत्र", "machines"),
    Load("भार", "load"),
    Sessions("सत्र", "sessions"),
    Shells("टर्मिनल", "shells"),
    RunsWith("विन्यास", "runs with"),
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
internal class Hindi(context: Context, word: String, size: Float, wide: Int) {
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

    private companion object { var face: Typeface? = null }
}

@Composable
internal fun hindi(word: String, size: Float, wide: Int = 92): Hindi {
    val context = LocalContext.current
    return remember(word, size, wide) { Hindi(context, word, size, wide) }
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
    /** Where a conversation ends and its pane begins: the rule folds round both corners and runs down
     *  a little at the sides ([shoulders]). Here too is the way to the latest, [LocalLatest]. */
    edge: Boolean = false,
    /** The room at its right end that something else takes. */
    taken: Dp = 0.dp,
    end: (@Composable () -> Unit)? = null,
) {
    val p = paint
    val color = when (pane) {
        Pane.NeedsYou, Pane.Asks -> p.attention
        Pane.Working -> p.run
        Pane.Failed -> p.bad
        else -> p.textSoft
    }
    val rule = when {
        // By day the quiet apricot is too near the ground to be an edge.
        pane == Pane.NeedsYou || pane == Pane.Asks -> if (edge && p.light) p.attention else p.attentionRule
        edge -> p.textDim
        else -> p.rule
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
                fun rule(from: Float, to: Float) = drawRect(rule, Offset(from, 0f), androidx.compose.ui.geometry.Size(to - from, thick))
                if (edge) shoulders(rule, if (word == null) null else text to text + word.ink.width)
                else if (word == null) rule(left, right) else rule(text + word.ink.width, right)
                if (word != null) {
                    translate(text - word.ink.left, under) { drawPath(word.path, color) }
                }
            }
            .padding(end = Guide.Right - Guide.Bearing)
            .hung(20.sp),
    ) {
        Spacer(Modifier.width(Guide.Margin + after - Guide.Bearing))
        Words(english, Modifier.weight(1f).alignByBaseline(), strong = true)
        val latest = LocalLatest.current.takeIf { edge }
        if (latest != null) Row(Modifier.alignByBaseline().press("Go to the latest", onClick = latest).padding(start = 16.dp, top = 14.dp, bottom = 14.dp, end = taken)) {
            if (taken == 0.dp) Words("latest", Modifier.padding(end = 8.dp).alignByBaseline())
            Glyph("down", p.text, Modifier.padding(end = Guide.Bearing).beside().alignByBaseline())
        } else if (note.isNotEmpty()) Words(note, Modifier.padding(start = 8.dp).alignByBaseline(), color = if (count) color else p.textDim, strong = count)
        if (end != null) androidx.compose.foundation.layout.Box(Modifier.alignByBaseline()) { end() }
    }
}

/** Goes to the end of a conversation, while the person is away from it. It stands in the headline of
 *  the pane under it and in place of its note: a strip of its own between the two hid where one
 *  ended and the other began. */
val LocalLatest = compositionLocalOf<(() -> Unit)?> { null }

/** The air between the last that scrolls and the edge, into which a word's vowel signs reach. */
val LEDGE = 16.dp

/** The edge's line, from corner to corner of the page and round them: it stops for a word's ink. It
 *  goes down at 8, where the page's corners stand. */
private fun DrawScope.shoulders(color: Color, word: Pair<Float, Float>?) {
    val one = 1.dp.toPx()
    val x = 8 * one
    val r = 12 * one
    val y = one / 2
    val down = 40 * one
    fun side(from: Float, turn: Float, to: Float) = drawPath(Path().apply {
        moveTo(from, down)
        lineTo(from, y + r)
        quadraticTo(from, y, from + turn * r, y)
        lineTo(to, y)
    }, color, style = Stroke(one))
    side(x, 1f, word?.first ?: (size.width / 2))
    side(size.width - x, -1f, word?.second ?: (size.width / 2))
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
