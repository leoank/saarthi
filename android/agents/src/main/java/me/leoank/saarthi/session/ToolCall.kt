package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.LastBaseline
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlin.math.roundToInt
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.isEditTool
import uniffi.saarthi_core.questionsOf
import uniffi.saarthi_core.toolVerb

/** A call as one line: a file with its count of lines and what changed in it, a command with its
 *  result at the right, any other tool by what it did. A tap opens the call's detail and what came
 *  of it. */
@Composable
internal fun ToolCall(call: Item, result: Item?, cwd: String, gap: Dp) {
    val p = paint
    // The diff Claude Code computed for the files the call changed shows at once, as the
    // terminal does; without one, an edit's own old and new text or a multi-line command
    // (the file being written, usually) shows instead. Everything else folds until tapped.
    val diff = result?.diff
    val edits = isEditTool(call.tool)
    val script = call.tool == "Bash" && call.detail?.contains('\n') == true
    var open by remember(call.seq) { mutableStateOf(diff == null && (edits || script)) }
    // A path under the session's directory reads better without it.
    val headline = call.text.removePrefix(cwd.trimEnd('/') + "/")
    val more = result != null || call.detail != null || headline.length > 80
    val changed = diff ?: call.detail?.takeIf { edits }
    val files = remember(changed) { changed?.let { filesOf(it, cwd) }.orEmpty() }
    // A file's name and its count stand over its lines: once, for a call that changes one.
    val one = files.singleOrNull()?.takeIf { edits }
    val came = result?.let { outcome(it, call.tool) }
    Lines(Modifier.press("Open or fold it", enabled = more) { open = !open }) {
        val line = if (edits) headline else said(call, headline)
        // Beside it where both fit on a line, else under it.
        val beside = came != null && line.length + came.first.length < 36
        Line(
            Modifier.step(gap),
            end = when {
                one != null -> ({ Count(one) })
                beside -> ({ Words(came!!.first, color = came.second) })
                else -> null
            },
        ) { Words(found(line), color = p.textSoft, lines = if (open) MANY else 2) }
        if (came != null && !beside && one == null && !(open && diff == null)) Line(Modifier.step(20.dp)) { Words(came.first, color = came.second) }
        if (result?.error == true && one != null) Line(Modifier.step(20.dp)) { Words(came!!.first, color = p.bad) }
        when {
            diff != null || edits && open -> for (f in files) DiffBlock(f, named = one == null)
            open && script -> LongText(call.detail!!, headline)
            // Its questions as asked, as JSON in the core's detail: listed with their options.
            open && call.tool == "AskUserQuestion" && call.detail != null -> CodeBlock(
                questionsOf(call.detail!!).joinToString("\n\n") { q ->
                    (if (q.header.isEmpty()) q.question else "${q.header}: ${q.question}") +
                        q.options.mapIndexed { i, o -> "\n  ${i + 1}. $o" }.joinToString("")
                },
                Modifier.step(24.dp),
            )
            open && call.detail != null -> CodeBlock(call.detail!!, Modifier.step(24.dp))
        }
        if (result != null && result.text.isNotBlank() && open && !edits && diff == null) Output(result, open = true, gap = 24.dp)
    }
}

/** A call in a line's few words: a command by itself, any other tool by what it did or its name. */
internal fun said(call: Item, headline: String = call.text): String = when (call.tool) {
    "Bash" -> headline
    "AskUserQuestion" -> "asked: $headline"
    // "read tally.py", but a tool's own name as it is written: "ExitPlanMode".
    else -> toolVerb(call.tool).let { v -> if (v.drop(1).any { it.isUpperCase() }) v else v.replaceFirstChar { it.lowercase() } } + " " + headline
}

/** What came of a call in a few words, and their colour: its one line, else how many it wrote. */
@Composable
private fun outcome(result: Item, tool: String): Pair<String, Color> {
    val text = result.text.trim()
    val lines = if (text.isEmpty()) 0 else text.count { it == '\n' } + 1
    return when {
        result.error -> listOf("failed", text.lineSequence().first()).filter { it.isNotEmpty() }.joinToString(": ") to paint.bad
        lines == 0 -> "no output" to paint.textDim
        lines > 1 -> "$lines lines" to paint.textDim
        // What a command printed on one line is usually the answer: a test that passed.
        tool == "Bash" -> text to paint.runBright
        else -> text to paint.textDim
    }
}

/** A tool's output: in a few words, or [open] as it was printed. */
@Composable
internal fun Output(result: Item, open: Boolean, gap: Dp) {
    val text = result.text.trim()
    val (few, color) = outcome(result, "")
    if (!open || text.isEmpty()) Line(Modifier.step(gap)) { Words(few, color = color) }
    else CodeBlock(text, Modifier.step(gap), color = if (result.error) paint.bad else paint.textSoft)
}

/** A long command shown as the terminal does: the first lines; a tap shows it whole. */
@Composable
private fun LongText(text: String, title: String) {
    var full by remember(text) { mutableStateOf(false) }
    val lines = remember(text) { text.lines() }
    val shown = if (lines.size <= SHORT_LINES) lines else lines.take(FIRST_LINES)
    CodeBlock(shown.joinToString("\n"), Modifier.step(24.dp).press("Show it whole") { full = true })
    if (shown.size < lines.size) MoreLines(lines.size - shown.size) { full = true }
    if (full) FullScreen(title, lines.map { Changed(null, it) }, close = { full = false })
}

/** A diff longer than this shows its first lines, the rest full screen. */
private const val SHORT_LINES = 18
private const val FIRST_LINES = 15

/** A line of a diff: `+`, `-`, `@` for a hunk's place, or null for one that did not change. */
internal class Changed(val kind: Char?, val text: String)

/** One file of a diff, by its path under the session's directory (empty when the diff names none). */
internal class ChangedFile(val path: String, val lines: List<Changed>) {
    val added = lines.count { it.kind == '+' }
    val removed = lines.count { it.kind == '-' }
}

/** A diff's files: `=== path` names one, `@@` a hunk's place in it. */
internal fun filesOf(diff: String, cwd: String): List<ChangedFile> {
    val files = ArrayList<Pair<String, ArrayList<Changed>>>()
    for (line in diff.lines()) {
        if (line.startsWith("=== ")) {
            files += line.removePrefix("=== ").removePrefix(cwd.trimEnd('/') + "/") to ArrayList()
            continue
        }
        if (files.isEmpty()) files += "" to ArrayList()
        files.last().second += when {
            line.startsWith("@@") -> Changed('@', line)
            line.startsWith("+") -> Changed('+', line.drop(1))
            line.startsWith("-") -> Changed('-', line.drop(1))
            else -> Changed(null, line.removePrefix(" "))
        }
    }
    // An edit's own old and new text comes with a space after the sign, a computed diff without.
    val changed = files.flatMap { it.second }.filter { it.kind == '+' || it.kind == '-' }
    if (files.singleOrNull()?.first == "" && changed.all { it.text.isEmpty() || it.text.startsWith(' ') }) {
        return listOf(ChangedFile("", files[0].second.map { if (it.kind == null) it else Changed(it.kind, it.text.removePrefix(" ")) }))
    }
    return files.filter { it.second.isNotEmpty() || it.first.isNotEmpty() }.map { (path, lines) ->
        // The place of the only hunk says nothing the lines do not.
        ChangedFile(path, if (lines.count { it.kind == '@' } == 1) lines.filter { it.kind != '@' } else lines)
    }
}

/** How many lines came and went. */
@Composable
private fun Count(f: ChangedFile) {
    val p = paint
    Words(
        buildAnnotatedString {
            if (f.added > 0) withStyle(SpanStyle(color = p.runBright)) { append("+${f.added}") }
            if (f.added > 0 && f.removed > 0) append(" ")
            if (f.removed > 0) withStyle(SpanStyle(color = p.bad)) { append("−${f.removed}") }
        },
        Modifier.semantics { contentDescription = "${f.added} lines added, ${f.removed} removed" },
    )
}

/** A file's changed lines, the first of a long diff; a tap opens it whole, full screen. */
@Composable
private fun DiffBlock(f: ChangedFile, named: Boolean) {
    var full by remember(f) { mutableStateOf(false) }
    val shown = if (f.lines.size <= SHORT_LINES) f.lines else f.lines.take(FIRST_LINES)
    if (named) Line(Modifier.step(24.dp), end = { Count(f) }) { Words(f.path, color = paint.textSoft) }
    DiffLines(shown, Modifier.step(24.dp).press("Show it whole") { full = true })
    if (shown.size < f.lines.size) MoreLines(f.lines.size - shown.size) { full = true }
    if (full) FullScreen(f.path.ifEmpty { "what changed" }, f.lines, close = { full = false })
}

/** Changed lines on their washes from edge to edge: `+` and `−` at the margin and the code
 *  behind them. Unwrapped, the code alone moves sideways. */
@Composable
private fun DiffLines(lines: List<Changed>, modifier: Modifier = Modifier) {
    val p = paint
    val wrap = LocalWrap.current.on
    fun wash(k: Char?) = when (k) { '+' -> p.runWash; '-' -> p.badWash; else -> Color.Transparent }
    if (wrap) {
        Column(modifier) { for (l in lines) DiffLine(l, Modifier.wash(wash(l.kind))) }
        return
    }
    // Every line is as high as the next, so the washes are drawn once behind them all.
    val high = with(LocalDensity.current) { 20.sp.roundToPx().toDp() }
    Row(
        modifier.drawBehind {
            lines.forEachIndexed { i, l -> drawRect(wash(l.kind), Offset(0f, i * high.toPx()), Size(size.width, high.toPx())) }
        }.padding(start = Guide.Margin - Guide.Bearing),
    ) {
        Column(Modifier.width(DiffSigns)) { for (l in lines) Box(Modifier.height(high)) { DiffSign(l.kind) } }
        Column(Modifier.weight(1f).horizontalScroll(rememberScrollState())) {
            for (l in lines) Words(found(l.text), Modifier.height(high), color = inkOf(l.kind), wrap = false)
        }
    }
}

@Composable
private fun DiffLine(l: Changed, modifier: Modifier = Modifier) = Line(modifier) {
    Row {
        Box(Modifier.width(DiffSigns).alignByBaseline()) { DiffSign(l.kind) }
        Words(found(l.text), Modifier.alignByBaseline(), color = inkOf(l.kind), lines = MANY)
    }
}

/** A sign and a letter's space. */
private val DiffSigns = 17.dp

@Composable
private fun DiffSign(kind: Char?) = Words(when (kind) { '+' -> "+"; '-' -> "−"; else -> "" }, color = inkOf(kind))

@Composable
private fun inkOf(kind: Char?): Color = when (kind) { '+' -> paint.runBright; '-' -> paint.bad; else -> paint.textDim }

@Composable
private fun MoreLines(n: Int, open: () -> Unit) =
    Line(Modifier.step(24.dp).press("Show it whole", onClick = open)) { Words("$n more lines", color = paint.textDim) }

/** A diff or a command whole, full screen, one list row per line so a long one scrolls
 *  smoothly; whether it wraps is chosen here too. */
@Composable
private fun FullScreen(title: String, lines: List<Changed>, close: () -> Unit) {
    val p = paint
    val wrap = LocalWrap.current
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Column(Modifier.fillMaxSize().background(p.ground).safeDrawingPadding()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                GlyphButton("close", "Close", p.text, before = 34.dp, after = 20.dp, onClick = close)
                Words(title, Modifier.weight(1f), strong = true)
                Quiet(if (wrap.on) "wrapped" else "unwrapped", "Wrap long lines or not", Modifier.padding(horizontal = Guide.Right, vertical = 14.dp), onClick = wrap.toggle)
            }
            Hairline()
            if (wrap.on) LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(vertical = 12.dp)) {
                items(lines) { DiffLine(it, Modifier.wash(when (it.kind) { '+' -> p.runWash; '-' -> p.badWash; else -> Color.Transparent })) }
            } else Box(Modifier.weight(1f).horizontalScroll(rememberScrollState())) {
                // As wide as its longest line, so that all move together.
                val wide = with(LocalDensity.current) { (8.4.sp * (lines.maxOfOrNull { it.text.length } ?: 0)).toDp() } + Guide.Margin + DiffSigns + Guide.Right
                LazyColumn(Modifier.width(wide).fillMaxSize(), contentPadding = PaddingValues(vertical = 12.dp)) {
                    items(lines) {
                        Row(Modifier.width(wide).background(when (it.kind) { '+' -> p.runWash; '-' -> p.badWash; else -> Color.Transparent })) {
                            Box(Modifier.padding(start = Guide.Margin - Guide.Bearing).width(DiffSigns)) { DiffSign(it.kind) }
                            Words(found(it.text), color = inkOf(it.kind), wrap = false)
                        }
                    }
                }
            }
        }
    }
}
