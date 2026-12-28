package me.leoank.saarthi

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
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
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.BlockKind
import uniffi.saarthi_core.markdownBlocks
import uniffi.saarthi_core.Span
import uniffi.saarthi_core.Table
import uniffi.saarthi_core.tableColumns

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

/** The Markdown that agents write, as the core reads it (ADR-0083), which `saarthi tui` draws from too. Its blocks are lines
 *  for [Lines], the first [gap] under what is before. */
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
                // Its rows are apart by more than two lines of text are.
                before.kind == BlockKind.TABLE -> 40.dp
                else -> 28.dp
            },
        )
        val words = inline(block.spans)
        // What belongs to a list's item stands under its words.
        val under = Modifier.padding(start = if (block.kind == BlockKind.HEADING) 0.dp else (17 * block.level.toInt()).dp)
        when (block.kind) {
            BlockKind.CODE -> CodeBlock(block.text, step, wrap = LocalWrap.current.on && !block.drawn, lang = if (block.drawn) "" else block.lang)
            // One size on a screen: a heading is its weight and the air over it.
            BlockKind.HEADING -> Line(step) { Words(words, style = Type.Strong, color = color, lines = MANY) }
            BlockKind.LIST_ITEM -> Line(step) {
                Row(under) {
                    Words(block.marker, Modifier.alignByBaseline(), color = p.textDim)
                    Words(words, Modifier.padding(start = 8.dp).alignByBaseline(), color = color, lines = MANY)
                }
            }
            BlockKind.QUOTE -> Line(step) {
                Words(
                    words,
                    under
                        .drawBehind { drawRect(p.ruleStrong, Offset(Guide.Bearing.toPx(), 0f), Size(1.dp.toPx(), size.height)) }
                        .padding(start = 17.dp),
                    color = p.textSoft,
                    lines = MANY,
                )
            }
            BlockKind.PARAGRAPH -> Line(step) { Words(words, under, color = color, lines = MANY) }
            BlockKind.TABLE -> block.table?.let { Line(step) { TableOf(it, under, color) } }
            BlockKind.RULE -> Line(step) { Hairline(Modifier.padding(start = Guide.Bearing), p.ruleStrong) }
        }
    }
}

/** A table: columns where their words have room, and on a narrow screen each row by itself, a line for each column with its
 *  name before it. Nothing of it goes sideways. */
@Composable
private fun TableOf(table: Table, modifier: Modifier, color: Color) = BoxWithConstraints(modifier) {
    val measurer = rememberTextMeasurer()
    val style = Type.Text
    val letter = with(LocalDensity.current) { remember(style, density, fontScale) { measurer.measure("0".repeat(20), style).size.width.toDp() / 20 } }
    val room = (maxWidth / letter).toInt()
    val columns = remember(table, room) { tableColumns(table, room.toUInt(), GAP.toUInt()) }
    val p = paint
    // A cell has a little more than its letters take, as they are not all of one width in every script.
    fun wide(letters: Int) = letter * letters + 1.dp
    // As wide as its columns; each row by itself takes the page's width.
    val whole = if (columns == null) Modifier else Modifier.width(columns.fold(letter * GAP * (columns.size - 1)) { w, n -> w + wide(n.toInt()) })
    // It begins where the words do, not where their boxes do.
    @Composable
    fun Rule() = Box(Modifier.fillMaxWidth().padding(start = Guide.Bearing).height(1.dp).background(p.rule))
    Column(whole, verticalArrangement = Arrangement.spacedBy(if (columns != null) 5.dp else 8.dp)) {
        if (columns != null) {
            val rows = listOf(table.head) + table.rows.map { it.cells }
            rows.forEachIndexed { n, cells ->
                if (n > 0) Rule()
                Row(horizontalArrangement = Arrangement.spacedBy(letter * GAP)) {
                    cells.forEachIndexed { i, cell ->
                        Words(
                            inline(cell.spans),
                            Modifier.width(wide(columns[i].toInt())).alignByBaseline(),
                            color = if (n == 0) p.textDim else color,
                            style = if (table.right[i]) style.copy(textAlign = TextAlign.End) else style,
                            lines = MANY,
                        )
                    }
                }
            }
        } else {
            val names = table.head.map { c -> c.spans.joinToString("") { it.text } }
            val longest = minOf(names.maxOf { it.length }, room / 3)
            // With large letters a name has no room beside what it names, and stands over it.
            val over = names.any { n -> n.split(' ').any { it.length > longest } }
            table.rows.forEachIndexed { n, row ->
                if (n > 0) Rule()
                Column {
                    row.cells.forEachIndexed { i, cell ->
                        // What a row does not say of itself is left out.
                        if (cell.spans.isNotEmpty() && over) {
                            Words(names[i], Modifier.padding(top = if (i > 0) 8.dp else 0.dp), color = p.textDim, lines = MANY)
                            Words(inline(cell.spans), color = color, lines = MANY)
                        } else if (cell.spans.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(letter * GAP)) {
                            Words(names[i], Modifier.width(wide(longest)).alignByBaseline(), color = p.textDim, lines = MANY)
                            Words(inline(cell.spans), Modifier.weight(1f).alignByBaseline(), color = color, lines = MANY)
                        }
                    }
                }
            }
        }
    }
}

/** Letters of air between two columns. */
private const val GAP = 2

/** As many lines as it takes. */
const val MANY = Int.MAX_VALUE

/** Text as it was typed or printed, on `surface` from edge to edge: code, a command, what a
 *  tool wrote. It wraps or scrolls sideways, as the app-wide choice says. In a [lang] its parts have their colours. */
@Composable
fun CodeBlock(text: String, modifier: Modifier = Modifier, color: Color = paint.text, wrap: Boolean = LocalWrap.current.on, lang: String = "") {
    Line(modifier.wash(paint.surface)) {
        Words(found(codeOf(text, lang)), Modifier.scrollUnlessWrapped(wrap), color = color, lines = MANY, wrap = wrap)
    }
}

/** A ground under lines, from edge to edge: their text begins at the margin, and a ground that began
 *  there too would cut into it. */
@Composable
fun Modifier.wash(color: Color): Modifier {
    val (from, until) = LocalGround.current
    return drawBehind { drawRect(color, Offset(from.toPx(), 0f), Size(size.width - (from + until).toPx(), size.height)) }
}

/** How far in such a ground begins and ends: at the edges, or where what it holds
 *  hangs from a line. */
val LocalGround = compositionLocalOf { 0.dp to 0.dp }

@Composable
private fun inline(spans: List<Span>): AnnotatedString {
    val code = paint.surface
    return found(buildAnnotatedString {
        for (s in spans) {
            val style = SpanStyle(
                fontWeight = if (s.bold) FontWeight.SemiBold else null,
                // Plex's italic is not carried: a slant is made of the upright.
                fontStyle = if (s.italic) FontStyle.Italic else null,
                background = if (s.code) code else Color.Unspecified,
                textDecoration = if (s.link != null) TextDecoration.Underline else if (s.struck) TextDecoration.LineThrough else null,
            )
            withStyle(style) { append(s.text) }
        }
    })
}
