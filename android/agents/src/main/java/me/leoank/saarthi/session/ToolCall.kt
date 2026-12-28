package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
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
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.ToolKind
import uniffi.saarthi_core.ToolResult
import uniffi.saarthi_core.verb

/** What a step holds, under its line: the change Claude Code computed or, without one, an edit's own
 *  old and new text; a long command and what it printed; an agent's task and its report. */
@Composable
internal fun StepOpened(call: Item, headline: String, files: List<ChangedFile>) {
    val result = call.result
    when {
        files.isNotEmpty() -> for (f in files) DiffBlock(f, named = files.size > 1, lang = f.path.ifEmpty { headline })
        call.kind == ToolKind.SHELL && call.detail?.contains('\n') == true -> LongText(call.detail!!, headline)
        // Not what its line says already.
        call.detail != null && call.detail!!.trim() != headline.trim() -> CodeBlock(call.detail!!, Modifier.step(24.dp))
    }
    if (result != null && files.isEmpty() && result.text.trim().let { '\n' in it || !result.error && it.length > 17 }) Output(result, open = true, gap = 24.dp, of = if (call.kind == ToolKind.READ) headline else "")
}

/** A call in a line's few words: a command by itself, any other tool by what it did or its name. */
internal fun said(call: Item, headline: String = call.text): String = when (call.kind) {
    ToolKind.SHELL -> headline
    ToolKind.ASK -> "asked: $headline"
    // "read tally.py", but a tool's own name as it is written: "ExitPlanMode".
    else -> verb(call.kind, call.tool).let { v -> if (v.drop(1).any { it.isUpperCase() }) v else v.replaceFirstChar { it.lowercase() } } + " " + headline
}

/** What came of a call in a few words, and their colour: its one line, else how many it wrote. */
@Composable
internal fun outcome(result: ToolResult, kind: ToolKind): Pair<String, Color> {
    val text = result.text.trim()
    val lines = if (text.isEmpty()) 0 else text.count { it == '\n' } + 1
    return when {
        result.error -> listOf("failed", text.lineSequence().first()).filter { it.isNotEmpty() }.joinToString(": ") to paint.bad
        lines == 0 -> "no output" to paint.textDim
        lines > 1 -> "$lines lines" to paint.textDim
        // What a command printed on one line is usually the answer: a test that passed.
        kind == ToolKind.SHELL -> text to paint.runBright
        else -> text to paint.textDim
    }
}

/** A tool's output: in a few words, or [open] as it was printed; [of] is the file that it is of. */
@Composable
internal fun Output(result: ToolResult, open: Boolean, gap: Dp, of: String = "") {
    val text = result.text.trim()
    val (few, color) = outcome(result, ToolKind.OTHER)
    if (!open || text.isEmpty()) Line(Modifier.step(gap)) { Words(few, color = color) }
    else if (of.isNotEmpty() && !result.error && numbered(text)) Numbered(text, of, Modifier.step(gap))
    else CodeBlock(text, Modifier.step(gap), color = if (result.error) paint.bad else paint.textSoft, lang = if (result.error) "" else of)
}

private val NUMBER = Regex("^ *\\d+[\t→]")

/** Whether these are a file's lines with their numbers, as Claude Code's Read says them. */
private fun numbered(text: String): Boolean = text.lineSequence().take(3).all { NUMBER.containsMatchIn(it) }

/** A file's lines behind their numbers, which are no part of the code. */
@Composable
private fun Numbered(text: String, file: String, modifier: Modifier) {
    val parts = remember(text) { text.lines().map { l -> (NUMBER.find(l)?.value.orEmpty()).let { it to l.drop(it.length) } } }
    val code = codeOf(remember(parts) { parts.joinToString("\n") { it.second } }, file).lined()
    val dim = SpanStyle(paint.textDim)
    val wide = parts.maxOf { it.first.length } - 1
    Line(modifier.wash(paint.surface)) {
        Words(found(buildAnnotatedString {
            code.forEachIndexed { i, l ->
                if (i > 0) append('\n')
                withStyle(dim) { append(parts[i].first.dropLast(1).trim().padStart(wide.coerceAtMost(6)) + " ") }
                append(l)
            }
        }), Modifier.scrollUnlessWrapped(LocalWrap.current.on), color = paint.textSoft, lines = MANY, wrap = LocalWrap.current.on)
    }
}

/** A long command shown as the terminal does: the first lines; a tap shows it whole. */
@Composable
private fun LongText(text: String, title: String) {
    var full by remember(text) { mutableStateOf(false) }
    val lines = remember(text) { text.lines() }
    val shown = if (lines.size <= SHORT_LINES) lines else lines.take(FIRST_LINES)
    CodeBlock(shown.joinToString("\n"), Modifier.step(24.dp).press("Show it whole") { full = true }, lang = COMMAND)
    if (shown.size < lines.size) MoreLines(lines.size - shown.size) { full = true }
    if (full) FullScreen(title, lines.map { Changed(null, it) }, COMMAND, close = { full = false })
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
internal fun Count(added: Int, removed: Int) {
    val p = paint
    Words(
        buildAnnotatedString {
            if (added > 0) withStyle(SpanStyle(color = p.runBright)) { append("+${added}") }
            if (added > 0 && removed > 0) append(" ")
            if (removed > 0) withStyle(SpanStyle(color = p.bad)) { append("−${removed}") }
        },
        Modifier.semantics { contentDescription = "${added} lines added, ${removed} removed" },
    )
}

/** A file's changed lines, the first of a long diff; a tap opens it whole, full screen. */
@Composable
private fun DiffBlock(f: ChangedFile, named: Boolean, lang: String) {
    var full by remember(f) { mutableStateOf(false) }
    val shown = if (f.lines.size <= SHORT_LINES) f.lines else f.lines.take(FIRST_LINES)
    if (named) Line(Modifier.step(24.dp), end = { Count(f.added, f.removed) }) { Words(f.path, color = paint.textSoft) }
    DiffLines(shown, lang, Modifier.step(24.dp).press("Show it whole") { full = true })
    if (shown.size < f.lines.size) MoreLines(f.lines.size - shown.size) { full = true }
    if (full) FullScreen(f.path.ifEmpty { "what changed" }, f.lines, lang, close = { full = false })
}

/** Changed lines on their washes from [LocalGround] to the edge: `+` and `−` at the margin and the code
 *  behind them. Unwrapped, the code alone moves sideways. */
@Composable
private fun DiffLines(lines: List<Changed>, lang: String, modifier: Modifier = Modifier) {
    val code = codeOf(lines, lang)
    val p = paint
    val wrap = LocalWrap.current.on
    val from = LocalGround.current.first
    fun wash(k: Char?) = when (k) { '+' -> p.runWash; '-' -> p.badWash; else -> Color.Transparent }
    if (wrap) {
        Column(modifier) { lines.forEachIndexed { i, l -> DiffLine(l, code[i], Modifier.wash(wash(l.kind))) } }
        return
    }
    // Every line is as high as the next, so the washes are drawn once behind them all.
    val high = with(LocalDensity.current) { 20.sp.roundToPx().toDp() }
    Row(
        modifier.drawBehind {
            lines.forEachIndexed { i, l -> drawRect(wash(l.kind), Offset(from.toPx(), i * high.toPx()), Size(size.width - from.toPx(), high.toPx())) }
        }.padding(start = (if (from > 0.dp) Guide.Text else Guide.Margin) - Guide.Bearing),
    ) {
        Column(Modifier.width(DiffSigns)) { for (l in lines) Box(Modifier.height(high)) { DiffSign(l.kind) } }
        Column(Modifier.weight(1f).horizontalScroll(rememberScrollState())) {
            lines.forEachIndexed { i, l -> Words(found(code[i]), Modifier.height(high), color = inkOf(l.kind), wrap = false) }
        }
    }
}

@Composable
internal fun DiffLine(l: Changed, code: AnnotatedString, modifier: Modifier = Modifier) = Line(modifier) {
    Row {
        Box(Modifier.width(DiffSigns).alignByBaseline()) { DiffSign(l.kind) }
        Words(found(code), Modifier.alignByBaseline(), color = inkOf(l.kind), lines = MANY)
    }
}

/** A sign and a letter's space. */
private val DiffSigns = 17.dp

@Composable
private fun DiffSign(kind: Char?) = Words(when (kind) { '+' -> "+"; '-' -> "−"; else -> "" }, color = when (kind) { '+' -> paint.runBright; '-' -> paint.bad; else -> paint.textDim })

/** The ground and the sign say what came and what went; the code on it has its own colours. What only stands round it steps back. */
@Composable
private fun inkOf(kind: Char?): Color = when (kind) { '+', '-' -> paint.text; '@' -> paint.textDim; else -> paint.textSoft }

/** Each line's code in its colours: what is there now read as one text and what was there as another, as a line means what those over
 *  it make of it. */
@Composable
internal fun codeOf(lines: List<Changed>, lang: String): List<AnnotatedString> {
    fun side(not: Char) = lines.filter { it.kind != not && it.kind != '@' }.joinToString("\n") { it.text }
    val gone = remember(lines) { lines.any { it.kind == '-' } }
    val now = codeOf(remember(lines) { side('-') }, lang, clear = true).lined()
    val was = if (gone) codeOf(remember(lines) { side('+') }, lang, clear = true).lined() else emptyList()
    var (n, w) = 0 to 0
    return lines.map { l ->
        when (l.kind) {
            '@' -> AnnotatedString(l.text)
            '-' -> was[w++]
            '+' -> now[n++]
            else -> now[n++].also { w++ }
        }
    }
}

@Composable
private fun MoreLines(n: Int, open: () -> Unit) =
    Line(Modifier.step(24.dp).press("Show it whole", onClick = open)) { Words("$n more lines", color = paint.textDim) }

/** A diff or a command whole, full screen, one list row per line so a long one scrolls
 *  smoothly; whether it wraps is chosen here too. */
@Composable
private fun FullScreen(title: String, lines: List<Changed>, lang: String, close: () -> Unit) {
    val p = paint
    val code = codeOf(lines, lang)
    // A command is no change: all of it is as bright.
    @Composable fun ink(l: Changed) = if (lang == COMMAND) p.text else inkOf(l.kind)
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
                itemsIndexed(lines) { i, it -> DiffLine(it, code[i], Modifier.wash(when (it.kind) { '+' -> p.runWash; '-' -> p.badWash; else -> Color.Transparent })) }
            } else Box(Modifier.weight(1f).horizontalScroll(rememberScrollState())) {
                // As wide as its longest line, so that all move together.
                val wide = with(LocalDensity.current) { (8.4.sp * (lines.maxOfOrNull { it.text.length } ?: 0)).toDp() } + Guide.Margin + DiffSigns + Guide.Right
                LazyColumn(Modifier.width(wide).fillMaxSize(), contentPadding = PaddingValues(vertical = 12.dp)) {
                    itemsIndexed(lines) { i, it ->
                        Row(Modifier.width(wide).background(when (it.kind) { '+' -> p.runWash; '-' -> p.badWash; else -> Color.Transparent })) {
                            Box(Modifier.padding(start = Guide.Margin - Guide.Bearing).width(DiffSigns)) { DiffSign(it.kind) }
                            Words(found(code[i]), color = ink(it), wrap = false)
                        }
                    }
                }
            }
        }
    }
}
