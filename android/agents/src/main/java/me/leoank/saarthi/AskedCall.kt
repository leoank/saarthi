package me.leoank.saarthi

import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.saarthi_core.AskedKind
import uniffi.saarthi_core.AskedLine
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.asked
import uniffi.saarthi_core.shownName

/** All of a call that is to be allowed (docs/design, *What is to be allowed is seen whole*): the question, then the call line by line, in the
 *  height that [modifier] leaves it. While its end was not in view, a line under it says how many lines are not and goes on by a page. */
@Composable
internal fun AskedCall(p: PendingInfo, reply: Reply, niche: Boolean, modifier: Modifier) {
    val lines = remember(p) { asked(p) }
    val digits = remember(lines) { lines.maxOf { it.number.toInt() }.toString().length }
    val code = codeOfAsked(lines, if (p.toolName == "Bash") COMMAND else "")
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val end by remember(list) { derivedStateOf { list.end() } }
    if (p.sandboxOff) SandboxOff()
    LazyColumn(modifier.place(list), list) {
        item { Column(Modifier.padding(bottom = if (niche) 7.dp else 0.dp)) { Asked("Allow ${shownName(p.toolName)}${if (p.sandboxOff) " without its sandbox" else ""}?", first = true, niche) } }
        itemsIndexed(lines) { i, l -> AskedLineOf(l, code[i], lines.getOrNull(i - 1), lines, digits) }
        // Its foot counts as seen where it is on the screen, also in a sheet that holds several calls and scrolls by itself.
        item { Box(Modifier.fillMaxWidth().onGloballyPositioned { if (it.boundsInWindow().height >= it.size.height - 1) reply.seen = true }.padding(bottom = 11.dp)) }
    }
    if (!end) {
        // The first of all is the question; the agent's own words are no line of the call.
        val rest by remember(list, lines) { derivedStateOf { lines.drop(list.seen().coerceAtLeast(0)).count { it.kind != AskedKind.ABOUT && it.kind != AskedKind.NOTE } } }
        Hairline(color = paint.attentionRule)
        Lines(Modifier.press("Go on to the rest") { reply.grown = true; scope.launch { list.animateScrollBy(list.layoutInfo.viewportSize.height * 0.9f, tween(260)) } }, foot = 13.dp, hang = true) {
            Line(Modifier.step(25.dp), sign = { GlyphSign("down", paint.attention) }, end = { if (!enlarged) Words("go on", color = paint.attention) }) {
                Words(if (rest > 0) "$rest more line${if (rest == 1) "" else "s"}" else "a little more", color = paint.attention, strong = true)
            }
        }
    }
}

/** Said before all else, and it does not scroll away. */
@Composable
private fun SandboxOff() = Lines(Modifier.padding(top = 7.dp).wash(paint.badWash), foot = 11.dp, hang = true) {
    Line(Modifier.step(22.dp), sign = { SignMark(Sign.Failed) }) { Words("its sandbox is off for this command", color = paint.bad, strong = true, lines = 2) }
}

/** The code of what is to be allowed in its colours, line by line, read from what is shown: a command's by the shell's reader, what is
 *  written into a file by the file's name, else in [lang]. Nothing in it is dim. */
@Composable
internal fun codeOfAsked(lines: List<AskedLine>, lang: String): List<AnnotatedString> {
    val file = remember(lines) { lines.firstOrNull { it.kind == AskedKind.PATH }?.text.orEmpty() }
    val what = remember(lines) { lines.filter { it.kind == AskedKind.WHAT } }
    // A line that is only wrapped goes on in the one before it.
    val text = remember(what) { buildString { what.forEachIndexed { i, l -> if (i > 0 && l.number > 0u) append('\n'); append(l.text) } } }
    val whole = codeOf(text, file.ifEmpty { lang }, clear = true)
    val changed = remember(lines) { lines.filter { it.kind == AskedKind.ADDED || it.kind == AskedKind.REMOVED }.map { Changed(if (it.kind == AskedKind.ADDED) '+' else '-', it.text) } }
    val diff = codeOf(changed, file)
    var (at, n, first) = Triple(0, 0, true)
    return lines.map { l ->
        when (l.kind) {
            AskedKind.WHAT -> {
                if (!first && l.number > 0u) at++
                first = false
                whole.subSequence(at, at + l.text.length).also { at += l.text.length }
            }
            AskedKind.ADDED, AskedKind.REMOVED -> diff[n++]
            else -> AnnotatedString(l.text)
        }
    }
}

@Composable
internal fun AskedLineOf(l: AskedLine, code: AnnotatedString, before: AskedLine?, all: List<AskedLine>, digits: Int) {
    val p = paint
    val begins = before?.kind != l.kind
    when (l.kind) {
        AskedKind.WHAT -> Column(Modifier.fillMaxWidth().wash(p.surface).padding(top = if (begins) 4.dp else 0.dp, bottom = if (all.lastOrNull { it.kind == AskedKind.WHAT } === l) 7.dp else 0.dp)) {
            Line { Row {
                // A line that is only wrapped has no number, and is not taken for one of its own.
                if (l.number > 0u) Words("${l.number}".padStart(digits) + " ", Modifier.alignByBaseline(), color = p.textDim)
                Words(code, Modifier.alignByBaseline(), lines = MANY)
            } }
        }
        AskedKind.PATH -> Lines(foot = 7.dp) {
            val added = all.count { it.kind == AskedKind.ADDED }
            val removed = all.count { it.kind == AskedKind.REMOVED }
            val whole = all.count { it.kind == AskedKind.WHAT }
            Line(Modifier.step(17.dp), end = { if (added + removed > 0) Count(added, removed) else if (whole > 0) Words("$whole line${if (whole == 1) "" else "s"}", color = p.textSoft) }) { Words(l.text.substringAfterLast('/'), strong = true, lines = 3) }
            Line(Modifier.step(20.dp)) { Words(l.text, color = p.textDim, lines = MANY) }
        }
        AskedKind.ADDED, AskedKind.REMOVED -> {
            val kind = if (l.kind == AskedKind.ADDED) '+' else '-'
            DiffLine(Changed(kind, l.text), code, Modifier.wash(if (kind == '+') p.runWash else p.badWash))
        }
        AskedKind.INPUT -> {
            // A long one goes over the whole width, under its name.
            val long = l.text.length > 80 || '\n' in l.text || l.name.length > 14 || enlarged && l.text.length > 24
            Lines(Modifier.padding(top = if (begins) 4.dp else 0.dp), foot = 5.dp) {
                if (long) {
                    Line(Modifier.step(17.dp)) { Words(l.name, color = p.textDim, lines = 2) }
                    Line(Modifier.step(20.dp)) { Words(l.text, lines = MANY) }
                } else Line(Modifier.step(17.dp)) { Row {
                    Words(l.name, Modifier.width(120.dp).alignByBaseline(), color = p.textDim)
                    Words(l.text, Modifier.alignByBaseline(), lines = MANY)
                } }
            }
        }
        AskedKind.NOTE -> Lines(Modifier.padding(top = 4.dp), foot = 7.dp) { Line(Modifier.step(17.dp)) { Words(l.text, color = if (all.any { it.kind == AskedKind.PATH }) p.textSoft else p.attention, lines = MANY) } }
        AskedKind.ABOUT -> Lines(Modifier.padding(top = 4.dp), foot = 5.dp) { Line(Modifier.step(17.dp)) { Words("it says: “${l.text}”", color = p.textDim, lines = MANY) } }
    }
}

/** Whether the last of it is in view, all of it: nothing that was not laid out yet counts. */
internal fun LazyListState.end(): Boolean = layoutInfo.run {
    val last = visibleItemsInfo.lastOrNull() ?: return false
    viewportSize.height > 0 && last.index == totalItemsCount - 1 && last.offset + last.size <= viewportEndOffset + 1
}

/** The last that is wholly in view, or -1. */
internal fun LazyListState.seen(): Int = layoutInfo.run { visibleItemsInfo.lastOrNull { it.offset + it.size <= viewportEndOffset + 1 }?.index ?: -1 }

/** A bar at the edge that says where in it one is, where there is more than is in view. */
@Composable
internal fun Modifier.place(list: LazyListState): Modifier {
    val p = paint
    return drawWithContent {
        drawContent()
        val info = list.layoutInfo
        val n = info.totalItemsCount
        if (n > 0 && (list.canScrollForward || list.canScrollBackward)) {
            val shown = info.visibleItemsInfo
            val from = (shown.firstOrNull()?.index ?: 0) / n.toFloat()
            val to = ((shown.lastOrNull()?.index ?: 0) + 1) / n.toFloat()
            val high = maxOf((to - from) * size.height, 16.dp.toPx())
            drawRect(p.rule, Offset(size.width - 6.dp.toPx(), 0f), Size(2.dp.toPx(), size.height))
            drawRect(p.textSoft, Offset(size.width - 7.dp.toPx(), minOf(from * size.height, size.height - high)), Size(4.dp.toPx(), high))
        }
    }
}
