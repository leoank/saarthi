package me.leoank.saarthi

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.BlockKind
import uniffi.saarthi_core.markdownBlocks
import uniffi.saarthi_core.markdownSpans

/** The words a search in the session looks for, marked wherever text shows them; empty
 *  when nothing is searched. */
val LocalFind = compositionLocalOf { "" }

/** [text] with each place it has one of the searched words marked in the colour of what needs the person. */
@Composable
fun found(text: AnnotatedString): AnnotatedString {
    // Each word on its own, as the hub's search matches them.
    val words = LocalFind.current.split(' ').filter { it.length >= 2 }
    if (words.isEmpty()) return text
    val mark = SpanStyle(background = paint.attention.copy(alpha = 0.38f), color = paint.text)
    var b: AnnotatedString.Builder? = null
    for (w in words) {
        var i = text.text.indexOf(w, ignoreCase = true)
        while (i >= 0) {
            (b ?: AnnotatedString.Builder(text).also { b = it }).addStyle(mark, i, i + w.length)
            i = text.text.indexOf(w, i + w.length, ignoreCase = true)
        }
    }
    return b?.toAnnotatedString() ?: text
}

@Composable
fun found(text: String): AnnotatedString = found(AnnotatedString(text))

/** Enough markdown for what Claude writes: headings, bullet and numbered lists, fenced
 *  code, tables and quotes as blocks; code, bold, italic and links inline. Anything else is
 *  shown as it is, never hidden. The rules are the core's (ADR-0083), which `saarthi tui`
 *  draws from too. Its blocks are lines for [Lines], the first [gap] under what is before. */
@Composable
fun Markdown(text: String, gap: Dp = 20.dp, color: Color = paint.text) {
    val blocks = remember(text) { markdownBlocks(text) }
    val p = paint
    blocks.forEachIndexed { i, block ->
        val before = blocks.getOrNull(i - 1)
        val step = Modifier.step(
            when {
                before == null -> gap
                block.kind == BlockKind.LIST_ITEM && before.kind == BlockKind.LIST_ITEM -> 20.dp
                block.kind == BlockKind.HEADING -> 40.dp
                else -> 28.dp
            },
        )
        when (block.kind) {
            BlockKind.CODE -> CodeBlock(block.text, step)
            // One size on a screen: a heading is its weight and the air over it.
            BlockKind.HEADING -> Line(step) { Words(inline(block.text), style = Type.Strong, color = color, lines = MANY) }
            BlockKind.LIST_ITEM -> Line(step) {
                Row(Modifier.padding(start = (17 * block.level.toInt()).dp)) {
                    Words(block.marker, Modifier.alignByBaseline(), color = p.textDim)
                    Words(inline(block.text), Modifier.padding(start = 8.dp).alignByBaseline(), color = color, lines = MANY)
                }
            }
            BlockKind.QUOTE -> Line(step) {
                Words(
                    inline(block.text),
                    Modifier
                        .drawBehind { drawRect(p.ruleStrong, Offset(Guide.Bearing.toPx(), 0f), Size(1.dp.toPx(), size.height)) }
                        .padding(start = 17.dp),
                    color = p.textSoft,
                    lines = MANY,
                )
            }
            BlockKind.PARAGRAPH -> Line(step) { Words(inline(block.text), color = color, lines = MANY) }
        }
    }
}

/** As many lines as it takes. */
const val MANY = Int.MAX_VALUE

/** Text as it was typed or printed, on `surface` from edge to edge: code, a command, what a
 *  tool wrote. It wraps or scrolls sideways, as the app-wide choice says. */
@Composable
fun CodeBlock(text: String, modifier: Modifier = Modifier, color: Color = paint.text, wrap: Boolean = LocalWrap.current.on) {
    Line(modifier.wash(paint.surface)) {
        Words(found(text), Modifier.scrollUnlessWrapped(wrap), color = color, lines = MANY, wrap = wrap)
    }
}

/** A ground under lines, from edge to edge: their text begins at the margin, and a ground that began
 *  there too would cut into it. */
@Composable
fun Modifier.wash(color: Color): Modifier {
    val (from, until) = LocalGround.current
    return drawBehind { drawRect(color, Offset(from.toPx(), 0f), Size(size.width - (from + until).toPx(), size.height)) }
}

/** How far in such a ground begins and ends: at the edges, between a pane's sides, or where what it holds
 *  hangs from a line. */
val LocalGround = compositionLocalOf { 0.dp to 0.dp }

/** What stands between a pane's sides ([walls]). */
val WALLED = 9.dp to 9.dp

@Composable
private fun inline(text: String): AnnotatedString {
    val code = paint.surface
    val spans = remember(text) { markdownSpans(text) }
    return found(buildAnnotatedString {
        for (s in spans) {
            val style = SpanStyle(
                fontWeight = if (s.bold) FontWeight.SemiBold else null,
                // Plex's italic is not carried: a slant is made of the upright.
                fontStyle = if (s.italic) FontStyle.Italic else null,
                background = if (s.code) code else Color.Unspecified,
                textDecoration = if (s.link != null) TextDecoration.Underline else null,
            )
            withStyle(style) { append(s.text) }
        }
    })
}
