package me.leoank.saarthi

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Message
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.Sender
import uniffi.saarthi_core.Thread
import uniffi.saarthi_core.ToolKind
import uniffi.saarthi_core.ToolResult

/** A quiet line that opens on a tap: the arrow on the signs' line says which way. */
@Composable
internal fun Fold(open: Boolean, label: String, gap: Dp, toggle: () -> Unit, words: @Composable () -> Unit) {
    Lines(Modifier.press(label, onClick = toggle)) {
        Line(Modifier.step(gap), sign = { GlyphSign(if (open) "down" else "next", paint.textDim) }) { words() }
    }
}

/** Told when something in the conversation is opened, which then grows under what is read. */
internal val LocalOpened = staticCompositionLocalOf<() -> Unit> { {} }

/** A row of the conversation as a terminal has it: what the person said behind the chevron, what
 *  Claude said without a sign, a call as one line with its result, thinking and a compaction's
 *  summary folded, notices quiet. [gap] is the air over it, from the baseline before, and [thread] its place in an opened stretch. */
@Composable
internal fun ConversationRow(item: Item, cwd: String, gap: Dp, thread: Thread = Thread.OUT, delivered: Boolean = false, edit: (String) -> Unit = {}) {
    val p = paint
    val threaded = thread != Thread.OUT
    val opened = LocalOpened.current
    when (item.role) {
        Role.USER -> UserTurn(item.text, gap, time = item.timeMs, state = if (delivered) "in the transcript" else null, edit = edit)
        Role.ASSISTANT -> Lines {
            Markdown(item.text, gap)
            Reply(item.text, item.timeMs)
        }
        Role.THINKING -> Box(Modifier.thread(threaded, thread == Thread.ON, gap, p.ruleStrong)) { Opening("thinking", gap, threaded) { Markdown(item.text, 24.dp, p.textDim) } }
        Role.TOOL -> if (item.kind == ToolKind.ASK) AskedLine(item, gap) else {
            var open by remember(item.id) { mutableStateOf(false) }
            StepLine(item, cwd, open, gap, over = threaded, under = thread == Thread.ON) { open = !open; if (open) opened() }
        }
        // What a command that the person ran printed.
        Role.OUTPUT -> {
            var open by remember(item.id) { mutableStateOf(false) }
            Lines(Modifier.press { open = !open; if (open) opened() }, hang = threaded) { Output(ToolResult(item.text, null, false), open, gap) }
        }
        // Claude Code's summary for itself after a compaction: folded, as it is not the person's.
        Role.COMPACTION -> Opening("compaction summary", gap) { Markdown(item.text, 24.dp, p.textSoft) }
        // Nobody typed it: it is from an agent or another session, or to an agent.
        Role.MESSAGE -> Opening(messageLabel(item.message), gap) { Markdown(item.text, 24.dp, p.textSoft) }
        // Among steps the line passes beside it.
        Role.SYSTEM -> Lines(if (threaded) Modifier.drawBehind { drawLine(p.ruleStrong, Offset(Guide.Sign.toPx(), 0f), Offset(Guide.Sign.toPx(), size.height), 1.dp.toPx()) } else Modifier, hang = threaded) { Line(Modifier.step(gap)) { Words(item.text, color = p.textDim, lines = MANY) } }
        // What stopped the turn, with an error's own words under it.
        Role.STOPPED -> Lines {
            Line(Modifier.step(gap)) { Words(item.text, color = p.bad, lines = MANY) }
            item.detail?.let { Line(Modifier.step(20.dp)) { Words(it, color = p.bad, lines = MANY) } }
        }
        Role.TURN -> TurnEnd(item.text, gap)
    }
}

internal fun messageLabel(m: Message?): String = when (m?.from) {
    Sender.AGENT -> if (m.report) "an agent's report" else "a message from an agent"
    Sender.PARENT -> "a message to an agent"
    else -> "a message from another session"
}

@Composable
private fun Opening(label: String, gap: Dp, hang: Boolean = false, content: @Composable () -> Unit) = Column {
    var open by remember(label) { mutableStateOf(false) }
    val opened = LocalOpened.current
    Fold(open, if (open) "Fold it" else "Open it", gap, { open = !open; if (open) opened() }) { Words(label, color = paint.textDim) }
    if (open) Lines(hang = hang, content = content)
}

/** The time and the cost of a turn that is over; a tap adds the tokens. */
@Composable
private fun TurnEnd(text: String, gap: Dp) {
    var whole by remember(text) { mutableStateOf(false) }
    Lines(Modifier.press(if (whole) "Show less" else "Show its tokens too") { whole = !whole }) { Line(Modifier.step(gap)) { Words(if (whole) text else turnEnd(text), color = paint.textDim, lines = MANY) } }
}

/** "14.2 s · $0.004" of the core's "14.2 s · 2.0k in · 400 out · 1.0k cached · $0.004"; one whose time is not known says only what
 *  it cost, or that it is done. */
internal fun turnEnd(text: String): String {
    val parts = text.split(" · ")
    val cost = parts.last().takeIf { it.startsWith("$") }
    return listOfNotNull(parts[0].takeIf { it != "Done" || cost == null }, cost.takeIf { parts.size > 1 }).joinToString(" · ")
}

/** Under a reply: its time, and *copy*, which asks how. */
@Composable
private fun Reply(text: String, timeMs: Long) {
    val clipboard = LocalClipboardManager.current
    var asking by remember { mutableStateOf(false) }
    Line(
        Modifier.step(20.dp),
        end = {
            Row(horizontalArrangement = Arrangement.spacedBy(17.dp)) {
                if (!asking) Quiet("copy") { asking = true } else {
                    Quiet("markdown", "Copy as Markdown") { asking = false; clipboard.setText(AnnotatedString(text)) }
                    Quiet("text", "Copy as text") { asking = false; clipboard.setText(AnnotatedString(plainText(text))) }
                }
            }
        },
    ) { Words(clockTime(timeMs), color = paint.textDim) }
}

/** A prompt the hub took from here, before the transcript echoes it, with the node's note. */
@Composable
internal fun SentTurn(x: Sent, gap: Dp) = UserTurn(x.text, gap, time = x.timeMs, state = x.note?.removePrefix("Sent · ")?.let { "sent, $it" } ?: "sent", open = true)

/** What the person said, behind the prompt's chevron. A tap shows its time, *edit* (which puts it
 *  back on the line, to say it again) and *copy* under it. */
@Composable
private fun UserTurn(text: String, gap: Dp, time: Long, state: String?, open: Boolean = false, edit: ((String) -> Unit)? = null) {
    val p = paint
    val clipboard = LocalClipboardManager.current
    var facts by remember { mutableStateOf(open) }
    // Photos the node saved and named in the text (ADR-0071) stand under it.
    val (words, images) = remember(text) { splitImages(text) }
    val dir = LocalPhotos.current
    val opened = LocalOpened.current
    Lines(if (open) Modifier else Modifier.press(if (facts) "Hide its time" else "Show its time, edit and copy") { facts = !facts; if (facts) opened() }, hang = true) {
        Line(Modifier.step(gap), sign = { GlyphSign("prompt") }) { Words(found(words), lines = MANY) }
        if (images.isNotEmpty()) Line(Modifier.step(12.dp).block()) {
            Row(Modifier.padding(start = Guide.Bearing).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                // Each as this phone kept it when it sent it.
                for (path in images) SentPhoto(path.substringAfterLast('/').replace(Regex("^\\d+-\\d+-"), ""), dir)
            }
        }
        if (facts) Line(
            Modifier.step(if (images.isEmpty()) 20.dp else 24.dp),
            end = if (edit == null) null else ({
                Row(horizontalArrangement = Arrangement.spacedBy(17.dp)) {
                    Quiet("edit", "Edit and resend") { edit(text) }
                    Quiet("copy") { clipboard.setText(AnnotatedString(text)) }
                }
            }),
        ) { Words(listOfNotNull(clockTime(time), state).joinToString(", "), color = p.textDim, lines = 3) }
    }
}

/** Where the open session's sent photos are kept on this phone (ADR-0071). */
internal val LocalPhotos = compositionLocalOf<java.io.File?> { null }

/** A photo in a sent prompt: its thumbnail from this phone's copy, opened full size on a
 *  tap; one sent from elsewhere, of which there is no copy here, is its name. */
@Composable
private fun SentPhoto(name: String, dir: java.io.File?) {
    val file = dir?.let { java.io.File(it, name) }
    val image by produceState<ImageBitmap?>(null, file) {
        value = file?.takeIf { it.isFile }?.let { f ->
            withContext(Dispatchers.IO) {
                runCatching { android.graphics.BitmapFactory.decodeFile(f.path)?.asImageBitmap() }.getOrNull()
            }
        }
    }
    var open by remember { mutableStateOf(false) }
    val shown = image
    if (shown == null) {
        Row {
            Glyph("photo", paint.textDim, Modifier.beside().alignByBaseline())
            Words(name, Modifier.padding(start = 8.dp).alignByBaseline(), color = paint.textDim)
        }
        return
    }
    Image(shown, name, contentScale = ContentScale.Crop, modifier = Modifier.size(96.dp).clickable { open = true })
    if (open) Dialog(onDismissRequest = { open = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(Modifier.fillMaxSize().background(paint.ground).clickable { open = false }, contentAlignment = Alignment.Center) {
            Image(shown, name, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
        }
    }
}

/** A prompt's words, and the paths of the photos the node added after them as
 *  `[Image: <path>]` lines (ADR-0071). */
private fun splitImages(text: String): Pair<String, List<String>> {
    val image = Regex("""^\[Image: (.+)]$""")
    val lines = text.trimEnd().lines()
    val tail = lines.takeLastWhile { image.matches(it.trim()) }
    if (tail.isEmpty()) return text to emptyList()
    return lines.dropLast(tail.size).joinToString("\n").trimEnd() to tail.map { image.find(it.trim())!!.groupValues[1] }
}

/** Markdown as plain text, for pasting where it would show as symbols: fences, emphasis,
 *  code ticks and heading marks go; a link keeps its text and its address. */
internal fun plainText(md: String): String = md.lines()
    .filterNot { it.trimStart().startsWith("```") }
    .joinToString("\n") { line ->
        line.replace(Regex("^#{1,6}\\s+"), "")
            .replace(Regex("\\[([^\\]]+)]\\(([^)]+)\\)"), "$1 ($2)")
            .replace(Regex("(\\*\\*|__)(.+?)\\1"), "$2")
            .replace(Regex("(?<![\\w*])[*_](\\S(?:.*?\\S)?)[*_](?![\\w*])"), "$1")
            .replace("`", "")
    }
