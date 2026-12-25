package me.leoank.saarthi

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.TurnSummary

/** A turn's one line: how long Claude worked and what it did, "worked for 2m 36s, 2 edits,
 *  3 reads", failures in pink; a tap opens or folds it. */
@Composable
internal fun TurnHeader(summary: TurnSummary, open: Boolean, working: Boolean, gap: Dp, toggle: () -> Unit) {
    val p = paint
    val failed = summary.failed.toInt()
    Fold(open, if (open) "Fold this turn" else "Show every step of this turn", gap, toggle) {
        Words(
            buildAnnotatedString {
                append((listOf(if (working) "so far" else "worked for ${summary.worked}") + summary.parts).joinToString(", "))
                if (failed > 0) withStyle(SpanStyle(color = p.bad)) { append(", $failed failed") }
            },
            color = p.textDim,
            lines = 2,
        )
    }
}

/** A quiet line that opens on a tap: the arrow on the signs' line says which way. */
@Composable
internal fun Fold(open: Boolean, label: String, gap: Dp, toggle: () -> Unit, words: @Composable () -> Unit) {
    Lines(Modifier.press(label, onClick = toggle)) {
        Line(Modifier.step(gap), sign = { GlyphSign(if (open) "down" else "next", paint.textDim) }) { words() }
    }
}

/** A row of the conversation as a terminal has it: what the person said behind the chevron, what
 *  Claude said without a sign, a call as one line with its result, thinking and a compaction's
 *  summary folded, notices quiet. [gap] is the air over it, from the baseline before. */
@Composable
internal fun ConversationRow(e: Entry, cwd: String, gap: Dp, delivered: Boolean = false, edit: (String) -> Unit = {}) {
    val item = e.item
    val p = paint
    when (item.role) {
        Role.USER -> UserTurn(item.text, gap, time = item.timeMs, state = if (delivered) "in the transcript" else null, edit = edit)
        Role.ASSISTANT -> Lines {
            Markdown(item.text, gap)
            Reply(item.text, item.timeMs)
        }
        Role.THINKING -> Opening("thinking", gap) { Markdown(item.text, 24.dp, p.textDim) }
        Role.TOOL -> ToolCall(item, e.result, cwd, gap)
        Role.TOOL_RESULT -> {
            var open by remember(item.seq) { mutableStateOf(false) }
            Lines(Modifier.press { open = !open }) { Output(item, open, gap) }
        }
        // Claude Code's summary for itself after a compaction: folded, as it is not the person's.
        Role.COMPACTION -> Opening("compaction summary", gap) { Markdown(item.text, 24.dp, p.textSoft) }
        Role.SYSTEM -> Lines { Line(Modifier.step(gap)) { Words(item.text, color = p.textDim, lines = MANY) } }
        Role.DAEMON -> Lines { Line(Modifier.step(gap)) { Words(item.text, color = p.bad, lines = MANY) } }
        Role.TURN -> Lines { Line(Modifier.step(gap)) { Words(item.text, color = p.textDim, lines = MANY) } }
    }
}

@Composable
private fun Opening(label: String, gap: Dp, content: @Composable () -> Unit) {
    var open by remember(label) { mutableStateOf(false) }
    Fold(open, if (open) "Fold it" else "Open it", gap, { open = !open }) { Words(label, color = paint.textDim) }
    if (open) Lines(content = content)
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

/** A quiet word to touch. */
@Composable
internal fun Quiet(word: String, label: String? = null, modifier: Modifier = Modifier, onClick: () -> Unit) =
    Words(word, modifier.press(label, onClick = onClick), color = paint.textDim)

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
    Lines(if (open) Modifier else Modifier.press(if (facts) "Hide its time" else "Show its time, edit and copy") { facts = !facts }) {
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
