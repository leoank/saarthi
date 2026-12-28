package me.leoank.saarthi

import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.saarthi_core.BackgroundTask
import uniffi.saarthi_core.Hub
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.Written
import uniffi.saarthi_core.WrittenLine
import uniffi.saarthi_core.WrittenSpan
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.shownText
import uniffi.saarthi_core.span
import androidx.compose.runtime.derivedStateOf

/** How a shell stands, by the design's signs. */
@Composable
private fun Stands(status: String) = when (status) {
    "running" -> SignMark(Sign.Works)
    "failed" -> SignMark(Sign.Failed)
    "completed" -> SignMark(Sign.Ready)
    else -> GlyphSign("stop", paint.textDim)
}

/** How long a shell has run, or ran: "running 4m", "ran 12s". */
private fun shellTook(t: BackgroundTask, now: Long): String {
    return when {
        t.status == "running" && t.startedMs > 0 -> "running ${span(now - t.startedMs)}"
        t.endedMs > 0 && t.startedMs > 0 -> "ran ${span(t.endedMs - t.startedMs)}"
        else -> t.status
    }
}

/** From here on, one that has written nothing more is quiet. */
private const val QUIET_MS = 60_000L

/** How a shell goes on or how it ended, in words, and no more than is known: *running 41m, quiet for 12m*, *failed with 101 after 6m*. */
internal fun shellSays(t: BackgroundTask, now: Long): String {
    val took = if (t.endedMs > 0 && t.startedMs > 0) " after ${span(t.endedMs - t.startedMs)}" else ""
    return when (t.status) {
        "running" -> shellTook(t, now) + when {
            t.wroteMs <= 0 -> ""
            now - t.wroteMs >= QUIET_MS -> ", quiet for ${span(now - t.wroteMs)}"
            else -> ", writes"
        }
        "completed" -> (if (t.exitCode == 0) "ended well" else "ended") + took
        "failed" -> "failed" + (t.exitCode?.let { " with $it" } ?: "") + took
        "stopped" -> "stopped$took"
        else -> "ended, nobody said how"
    }
}

/** Running first, then the latest started (phase PHS-20261214-rk9bm8 item 8). */
private fun shellOrder(tasks: List<BackgroundTask>): List<BackgroundTask> =
    tasks.sortedWith(compareBy<BackgroundTask> { it.status != "running" }.thenByDescending { it.startedMs })

/** The session's background shells in a line over the prompt's (phase PHS-20261209-gmam6v
 *  item 17, made to say more in PHS-20261214-rk9bm8 item 8): the shell running longest, what
 *  it does and for how long, and how many more; a tap lists them. */
@Composable
internal fun ShellsLine(tasks: List<BackgroundTask>, open: () -> Unit) {
    val running = shellOrder(tasks).filter { it.status == "running" }
    val ended = tasks.size - running.size
    val lead = running.minByOrNull { it.startedMs }
    Act(
        lead?.let { it.description.ifEmpty { it.command.lineSequence().firstOrNull().orEmpty() } } ?: if (ended == 1) "1 shell ended" else "$ended shells ended",
        listOfNotNull(lead?.let { shellTook(it, System.currentTimeMillis()).removePrefix("running ") }, (running.size - 1).takeIf { it > 0 }?.let { "+$it" }).joinToString(" "),
        icon = "machine",
        leads = true,
        onClick = open,
    )
}

/** The background shells as they go on, asked for while somebody looks: the session's own list has neither their last line nor when
 *  they wrote. */
@Composable
private fun shellsNow(model: AgentsModel, s: SessionInfo): List<BackgroundTask> {
    var told by remember(s.id) { mutableStateOf<Map<String, BackgroundTask>>(emptyMap()) }
    WhileShown(s.id, model.conn.link) {
        while (true) {
            runCatching { model.conn.connection?.tasks(s.id) }.getOrNull()?.let { all -> Stir.still(); told = all.associateBy { it.id } }
            delay(3_000)
        }
    }
    // What the session says of one is never older than that.
    return shellOrder(s.backgroundTasks.map { t -> told[t.id]?.takeIf { it.status == t.status }?.copy(command = t.command, description = t.description) ?: t })
}

/** The session's background shells (docs/design, *Background shells*): a list that says of each how it goes on and what it said last,
 *  and a page for the one that is touched. Beside the talk [steps] goes back to those. */
@Composable
internal fun ShellsList(model: AgentsModel, s: SessionInfo, modifier: Modifier, steps: (() -> Unit)? = null) {
    var shown by rememberSaveable { mutableStateOf<String?>(null) }
    val tasks = shellsNow(model, s)
    val now = clock()
    val at = tasks.indexOfFirst { it.id == shown }
    val p = paint
    OnBack(at >= 0) { shown = null }
    // The next time it begins with the list again.
    val seen = LocalShown.current
    LaunchedEffect(Unit) { snapshotFlow { seen.value }.collectLatest { if (!it) { Stir.still(); shown = null } } }
    Column(modifier) {
        if (at >= 0) {
            fun to(step: Int) = { shown = tasks[(at + step).mod(tasks.size)].id }
            key(shown) { ShellPage(model, s, tasks[at], now, back = { shown = null }, before = if (tasks.size > 1) to(-1) else null, next = if (tasks.size > 1) to(1) else null) }
            return@Column
        }
        Headline(Pane.Shells, Modifier.padding(top = 34.dp, bottom = 10.dp), english = "background", note = tasks.count { it.status == "running" }.let { if (it > 0) "$it running" else "none runs" }, end = steps?.let { { Quiet("steps", "Show the steps", Modifier.padding(start = 16.dp), onClick = it) } })
        LazyColumn(Modifier.weight(1f, fill = false).grows(), contentPadding = PaddingValues(bottom = 16.dp)) {
            items(tasks, key = { it.id }) { t ->
                Lines(Modifier.press("What it wrote") { shown = t.id }, foot = 17.dp, hang = true) {
                    Line(Modifier.step(25.dp), sign = { Stands(t.status) }) { Words(shownName(t.description).ifEmpty { "a shell" }, strong = true, lines = 2) }
                    Line(Modifier.step(20.dp)) { Says(t, now, if (t.status == "failed") p.bad else p.textSoft) }
                    // Of one that failed what went wrong first, where a line says so.
                    val said = if (t.status == "failed") t.firstError.ifEmpty { t.lastLine } else t.lastLine
                    if (said.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(shownText(said), color = p.textDim) }
                    // From a machine that does not say it, what runs there.
                    else if (t.command.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(codeOf(shownText(t.command.lineSequence().first()), COMMAND), color = p.textDim) }
                }
            }
        }
    }
}

/** How a shell goes on: words that alone go on with the time. */
@Composable
private fun Says(t: BackgroundTask, now: State<Long>, color: Color, more: String = "") {
    val said by remember(t) { derivedStateOf { shellSays(t, now.value) } }
    Words(said + more, color = color, lines = 2)
}

@Composable
internal fun ShellsSheet(model: AgentsModel, s: SessionInfo, up: () -> Boolean, raise: () -> Unit, dismiss: () -> Unit) = Sheet(dismiss, up, raise) { ShellsList(model, s, Modifier.fillMaxHeight(0.92f)) }

/** A line of what a shell wrote, once for as many [times] as it stands there in a row. */
internal class Wrote(val line: WrittenLine, val text: String, val times: Int)

/** Lines that only repeat are one. */
internal fun folded(lines: List<WrittenLine>): List<Wrote> {
    val out = ArrayList<Wrote>()
    for (l in lines) {
        val text = l.spans.joinToString("") { it.text }
        val last = out.lastOrNull()
        if (last != null && last.text == text && text.isNotBlank()) out[out.size - 1] = Wrote(last.line, text, last.times + 1) else out += Wrote(l, text, 1)
    }
    return out
}

/** How far back a program may still write over its lines, as those do that redraw several at once. */
private const val REDRAWN = 80

/** What one shell wrote, followed: only what came since is asked for, and read off the thread that draws. */
private class ShellOutput(private val hub: () -> Hub?, private val session: String, private val task: String) {
    var lines by mutableStateOf<List<Wrote>?>(null)
        private set
    /** Something came before the first of them, or between, that is not here. */
    var cut by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    private var written = Written()
    private var raw = ArrayList<WrittenLine>()
    private var gone = 0
    private var next = ""

    suspend fun load(describe: (Exception) -> String) {
        val h = hub() ?: return
        try {
            val got = h.taskOutputSince(session, task, next)
            withContext(Dispatchers.Default) {
                // The file began again; an older machine gives the whole end each time.
                if (got.anew || next.isEmpty()) { written = Written(); raw = ArrayList(); gone = 0; cut = false }
                next = got.next
                if (got.output.isNotEmpty() || lines == null) {
                    written.take(got.output)
                    val went = written.gone().toInt()
                    raw = ArrayList(raw.drop(went - gone))
                    gone = went
                    val from = (raw.size - REDRAWN).coerceAtLeast(0)
                    raw = ArrayList(raw.subList(0, from)).apply { addAll(written.lines(from.toUInt())) }
                    lines = folded(raw)
                }
            }
            if (got.truncated || gone > 0) cut = true
            error = null
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            error = describe(e)
        }
    }

    fun whole(): String = raw.joinToString("\n") { l -> l.spans.joinToString("") { it.text } }
}

/** An address that another machine than its own can reach, as a line has it, with the scheme that a browser opens. */
private val ADDRESS = Regex("https?://[A-Za-z0-9.-]+(:\\d+)?(/[A-Za-z0-9._~/?#@!$&*+,;=%-]*)?")

internal fun addressIn(lines: List<String>): String? = lines.asReversed().firstNotNullOfOrNull { l ->
    ADDRESS.findAll(l).map { it.value.trimEnd('.', ',', ';') }.firstOrNull { a -> a.substringAfter("://").substringBefore('/').substringBefore(':').let { it != "localhost" && !it.startsWith("127.") && it != "0.0.0.0" } }
}

/** One shell: what it wrote, the last of it first and followed until one scrolls up; under it what runs, folded; and what one can do. */
@Composable
private fun ColumnScope.ShellPage(model: AgentsModel, s: SessionInfo, t: BackgroundTask, now: State<Long>, back: () -> Unit, before: (() -> Unit)?, next: (() -> Unit)?) {
    val p = paint
    val conn = model.conn
    val running = t.status == "running"
    val out = remember { ShellOutput({ conn.connection }, s.id, t.id) }
    LaunchedEffect(running) {
        out.load(conn::describe)
        while (running) { delay(2_000); out.load(conn::describe) }
    }
    val lines = out.lines
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    var find by remember { mutableStateOf<TextFieldValue?>(null) }
    var whole by remember { mutableStateOf(false) }
    var stopping by remember { mutableStateOf(false) }
    var opening by remember { mutableStateOf<String?>(null) }
    val query = find?.text?.trim().orEmpty()
    val shown = remember(lines, query) { if (query.isEmpty()) lines.orEmpty() else lines.orEmpty().filter { it.text.contains(query, ignoreCase = true) } }
    // Followed until a finger moves it up, and again once it is at the end.
    var follow by remember { mutableStateOf(true) }
    LaunchedEffect(list) { snapshotFlow { list.isScrollInProgress to list.canScrollForward }.collect { (moves, more) -> if (!more) follow = true else if (moves) follow = false } }
    LaunchedEffect(shown) { if (follow && shown.isNotEmpty()) list.scrollToItem(shown.size) }
    Row(Modifier.padding(top = 9.dp)) {
        Box(Modifier.weight(1f).press("Back to the shells", onClick = back)) {
            Lines(foot = 9.dp, hang = true) {
                Line(Modifier.step(34.dp), sign = { GlyphSign("back", p.text) }) { Words(shownName(t.description).ifEmpty { "a shell" }, strong = true, lines = 2) }
                Line(Modifier.step(20.dp)) { Says(t, now, if (t.status == "failed") p.bad else p.textDim, if (running && lines != null && lines.isEmpty() && t.wroteMs <= 0) ", has written nothing" else "") }
            }
        }
        if (before != null) GlyphButton("up", "The shell before", p.text, modifier = Modifier.padding(top = 5.dp), before = 14.dp, after = 14.dp, onClick = before)
        if (next != null) GlyphButton("down", "The next shell", p.text, modifier = Modifier.padding(top = 5.dp), before = 14.dp, after = Guide.Right, onClick = next)
    }
    val written = find
    val address = remember(lines) { addressIn(lines.orEmpty().map { it.text }) }
    if (written != null) Column(Modifier.background(p.surface)) {
        Hairline(color = p.textSoft)
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        Lines(foot = 15.dp) {
            Line(Modifier.step(33.dp), sign = { GlyphSign("find", p.text) }, end = { GlyphButton("close", "Stop finding", p.textSoft, after = Guide.Bearing, modifier = Modifier.beside()) { find = null } }) {
                Writing(written, { find = it.copy(text = it.text.replace("\n", "")) }, "find in ${lines.orEmpty().sumOf { it.times }} lines", Modifier.focusRequester(focus), lines = 1)
            }
        }
    } else if (address != null) Act(address, "open it", icon = "web") { opening = address }
    CompositionLocalProvider(LocalFind provides query) {
        SelectionContainer(Modifier.weight(1f)) {
            LazyColumn(Modifier.fillMaxSize().background(p.surface), list, PaddingValues(vertical = 9.dp)) {
                if (lines == null || shown.isEmpty()) item {
                    val said = out.error ?: when {
                        lines == null -> "one moment"
                        query.isNotEmpty() -> "No line has that."
                        running -> "It has written nothing yet. That may be right for what it does."
                        else -> "It wrote nothing."
                    }
                    Lines { Line(Modifier.step(20.dp)) { Words(said, color = if (out.error != null) p.bad else p.textDim, lines = 5) } }
                } else {
                    itemsIndexed(shown) { i, l -> Column {
                        if (i == 0 && out.cut && query.isEmpty()) Lines { Line { Words("what came before is not kept", color = p.textDim) } }
                        WroteLine(l)
                    } }
                    // What one scrolls to, so that the last line stands whole however long it is.
                    item(key = "end") { Spacer(Modifier.height(1.dp)) }
                }
            }
        }
    }
    val errors = shown.count { it.line.error }
    Column(Modifier.background(p.surface)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(p.rule))
        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp * grown).padding(start = Guide.Margin - Guide.Bearing, end = Guide.Right), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            if (errors > 0) Words(if (errors == 1) "to the error" else "to the first of $errors errors", Modifier.reach { follow = false; scope.launch { list.scrollToItem((shown.indexOfFirst { it.line.error } - 1).coerceAtLeast(0)) } }, color = p.bad) else Spacer(Modifier.width(1.dp))
            if (!follow) Quiet(if (running) "follow it" else "to the end", on = true) { follow = true; scope.launch { list.scrollToItem(shown.size) } }
            else if (shown.isNotEmpty()) Words(if (running) "followed" else "the end", color = p.textDim)
        }
    }
    val clipboard = LocalClipboardManager.current
    if (t.command.isNotEmpty()) {
        Lines(Modifier.press(if (whole) "Fold it" else "Show all of it") { whole = !whole }, foot = 15.dp) {
            Line(Modifier.step(28.dp), sign = { GlyphSign("shell", p.textDim) }, end = { Glyph(if (whole) "up" else "down", p.textDim, Modifier.padding(end = Guide.Bearing).beside()) }) {
                Words(codeOf(shownText(if (whole) t.command else t.command.lineSequence().first()), COMMAND, clear = true), Modifier.then(if (whole) Modifier.heightIn(max = 160.dp).verticalScroll(rememberScrollState()) else Modifier), lines = if (whole) MANY else 1)
            }
        }
        if (whole) Acts { Ask("copy the command") { clipboard.setText(AnnotatedString(t.command)); conn.say("The command is copied") } }
    }
    Hairline()
    val context = LocalContext.current
    Acts(Modifier.padding(bottom = 6.dp)) {
        if (!lines.isNullOrEmpty()) {
            if (find == null) Ask("find") { find = TextFieldValue("") }
            Ask("copy") { val all = out.whole().takeLast(CARRIED); clipboard.setText(AnnotatedString(all)); conn.say("${all.count { it == '\n' } + 1} lines are copied") }
            Ask("share") {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, t.description).putExtra(Intent.EXTRA_TEXT, out.whole().takeLast(CARRIED))
                context.startActivity(Intent.createChooser(send, null))
            }
        }
        if (running) Ask("stop it", bad = true) { stopping = true }
    }
    if (stopping) AsksFirst("stop this shell?", "${shownName(t.description).ifEmpty { "It" }} ends where it is; the session goes on.", keep = "let it run", go = "stop it", dismiss = { stopping = false }) {
        stopping = false
        model.stopTask(s, t.id)
    }
    opening?.let { a ->
        val open = LocalUriHandler.current
        Sheet({ opening = null }) {
            Lines(foot = 15.dp, hang = true) {
                Line(Modifier.step(34.dp), sign = { GlyphSign("web", p.text) }) { Words("open this in the browser?", strong = true, lines = 2) }
                Line(Modifier.step(24.dp)) { Words(a, lines = MANY) }
                Line(Modifier.step(24.dp)) { Words("The shell wrote it. Whether this phone reaches it depends on the network.", color = p.textSoft, lines = 3) }
            }
            Ends("open it", keep = "not now", onKeep = { opening = null }, felt = false) { opening = null; runCatching { open.openUri(a) }.onFailure { conn.say("No app here opens it") } }
        }
    }
}

/** The end of an output that goes to another app: Android takes no more at once. */
private const val CARRIED = 200_000

@Composable
private fun WroteLine(w: Wrote) {
    val p = paint
    val text = remember(w, p) {
        buildAnnotatedString {
            for (s in w.line.spans) withStyle(inkOf(s, p)) { append(shownText(s.text)) }
            if (w.times > 1) withStyle(SpanStyle(p.textDim)) { append("  ${w.times} times") }
        }
    }
    Line(if (w.line.error) Modifier.background(p.badWash) else Modifier) { Words(found(text), color = if (w.line.error) p.bad else p.text, lines = MANY) }
}

/** A terminal's colour here. Its sixteen are roles of the theme; one of its own is kept where it can be read. */
private fun inkOf(s: WrittenSpan, p: Palette): SpanStyle {
    val of = s.colour?.toInt()?.let { c ->
        when (c) {
            0, 8 -> p.textDim
            1, 9 -> p.bad
            2, 10 -> p.runBright
            3, 11 -> p.codeValue
            4, 12 -> p.codeText
            5, 13 -> p.codeWord
            6, 14 -> p.run
            7, 15 -> p.text
            in 16..231 -> Color(step((c - 16) / 36), step((c - 16) / 6 % 6), step((c - 16) % 6))
            in 232..255 -> (8 + 10 * (c - 232)).let { Color(it, it, it) }
            else -> Color(0xFF000000.toInt() or (c and 0xFFFFFF))
        }
    }?.takeIf { it.reads(p.surface) }
    return SpanStyle(
        color = of ?: if (s.dim) p.textSoft else Color.Unspecified,
        fontWeight = if (s.bold) FontWeight.SemiBold else null,
        fontStyle = if (s.italic) FontStyle.Italic else null,
        background = if (s.inverse || s.ground != null) p.rule else Color.Unspecified,
        textDecoration = if (s.underline) TextDecoration.Underline else null,
    )
}

/** One of the six steps of a colour in a terminal's cube. */
private fun step(n: Int) = if (n == 0) 0 else 55 + 40 * n

private fun Color.reads(on: Color): Boolean {
    val (a, b) = luminance() to on.luminance()
    return (maxOf(a, b) + 0.05f) / (minOf(a, b) + 0.05f) >= 4.5f
}
