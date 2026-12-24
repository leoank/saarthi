package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.BlockKind
import uniffi.saarthi_core.markdownBlocks
import uniffi.saarthi_core.markdownSpans

/** The words a search in the session looks for, marked wherever text shows them; empty
 *  when nothing is searched. */
val LocalFind = compositionLocalOf { "" }

/** [text] with each place it has one of the searched words marked in the flame's amber. */
@Composable
fun found(text: AnnotatedString): AnnotatedString {
    // Each word on its own, as the hub's search matches them.
    val words = LocalFind.current.split(' ').filter { it.length >= 2 }
    if (words.isEmpty()) return text
    val mark = SpanStyle(background = Flame.Hot.copy(alpha = 0.38f), color = Flame.Text)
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
 *  draws from too. */
@Composable
fun Markdown(text: String, modifier: Modifier = Modifier, style: TextStyle = MaterialTheme.typography.bodyLarge) {
    val blocks = remember(text) { markdownBlocks(text) }
    Column(modifier) {
        for (block in blocks) when (block.kind) {
            BlockKind.CODE -> CodeBlock(block.text)
            BlockKind.HEADING -> Text(
                inline(block.text),
                style = if (block.level <= 2u) MaterialTheme.typography.titleMedium else MaterialTheme.typography.titleSmall,
                modifier = Modifier.padding(top = 8.dp, bottom = 2.dp),
            )
            BlockKind.LIST_ITEM -> Row(Modifier.padding(start = (12 * block.level.toInt()).dp, top = 2.dp)) {
                Text(block.marker, style = style, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.width(8.dp))
                Text(inline(block.text), style = style)
            }
            // The row is as tall as the text, and the bar as tall as the row.
            BlockKind.QUOTE -> Row(Modifier.padding(vertical = 2.dp).height(IntrinsicSize.Min)) {
                Spacer(Modifier.width(3.dp).fillMaxHeight().background(MaterialTheme.colorScheme.outlineVariant))
                Text(
                    inline(block.text),
                    style = style,
                    fontStyle = FontStyle.Italic,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 10.dp),
                )
            }
            BlockKind.PARAGRAPH -> Text(inline(block.text), style = style, modifier = Modifier.padding(vertical = 3.dp))
        }
    }
}

@Composable
fun CodeBlock(text: String, modifier: Modifier = Modifier) {
    val wrap = LocalWrap.current.on
    Text(
        found(text),
        fontFamily = Mono,
        style = MaterialTheme.typography.bodySmall,
        softWrap = wrap,
        modifier = modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh, RoundedCornerShape(8.dp))
            .padding(10.dp)
            .scrollUnlessWrapped(wrap),
    )
}

@Composable
private fun inline(text: String): AnnotatedString {
    val codeBg = MaterialTheme.colorScheme.surfaceContainerHigh
    val link = MaterialTheme.colorScheme.primary
    val spans = remember(text) { markdownSpans(text) }
    return found(buildAnnotatedString {
        for (s in spans) {
            val style = SpanStyle(
                fontWeight = if (s.bold) FontWeight.SemiBold else null,
                fontStyle = if (s.italic) FontStyle.Italic else null,
                fontFamily = if (s.code) Mono else null,
                background = if (s.code) codeBg else androidx.compose.ui.graphics.Color.Unspecified,
                color = if (s.link != null) link else androidx.compose.ui.graphics.Color.Unspecified,
            )
            withStyle(style) { append(s.text) }
        }
    })
}
