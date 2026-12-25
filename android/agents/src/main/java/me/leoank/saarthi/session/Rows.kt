package me.leoank.saarthi

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Done
import androidx.compose.material.icons.filled.DoneAll
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.Row
import uniffi.saarthi_core.TurnSummary

/** A turn's one line: how long Claude worked and what it did, "Worked for 2m 36s · 2 edits ·
 *  3 reads · 1 command", failures in red; *Working…* with a breathing dot while it runs. A
 *  tap opens or folds it. */
@Composable
internal fun TurnHeader(summary: TurnSummary, open: Boolean, working: Boolean, toggle: () -> Unit) {
    val parts = summary.parts
    val failed = summary.failed.toInt()
    val label = if (working) "Working…" else "Worked for ${summary.worked}"
    val pulse by rememberInfiniteTransition(label = "pulse").animateFloat(
        initialValue = 0.3f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(900), RepeatMode.Reverse),
        label = "alpha",
    )
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .clickable(onClick = toggle)
            .padding(vertical = 6.dp),
    ) {
        Icon(
            if (open) Icons.Filled.ExpandMore else Icons.Filled.ChevronRight,
            if (open) "Fold this turn" else "Show every step of this turn",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(6.dp))
        if (working) {
            Box(
                Modifier
                    .size(8.dp)
                    .graphicsLayer { alpha = pulse }
                    .background(MaterialTheme.colorScheme.primary, CircleShape),
            )
            Spacer(Modifier.width(8.dp))
        }
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = if (working) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface)) {
                    append(label)
                }
                withStyle(SpanStyle(color = MaterialTheme.colorScheme.onSurfaceVariant)) {
                    parts.forEach { append(" · $it") }
                }
                if (failed > 0) {
                    withStyle(SpanStyle(color = MaterialTheme.colorScheme.error)) { append(" · $failed failed") }
                }
            },
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** The terminal's shapes, loosely: the person's prompt as a boxed line, Claude's text as
 *  rendered markdown, a tool call as one line with its output folded beneath, thinking
 *  folded, notices as captions. */
@Composable
internal fun ConversationRow(e: Entry, cwd: String, delivered: Boolean = false, edit: (String) -> Unit = {}) {
    val item = e.item
    val clipboard = LocalClipboardManager.current
    when (item.role) {
        Role.USER -> Column(horizontalAlignment = Alignment.End, modifier = Modifier.fillMaxWidth()) {
            UserTurn(item.text, ticks = if (delivered) 2 else 0, timeMs = item.timeMs)
            Row {
                TurnAction(Icons.Filled.ContentCopy, "Copy") { clipboard.setText(AnnotatedString(item.text)) }
                TurnAction(Icons.Filled.Edit, "Edit and resend") { edit(item.text) }
            }
        }
        // Claude's text as it reads, unboxed; its time and the copies under it.
        Role.ASSISTANT -> Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
            Markdown(item.text, Modifier.fillMaxWidth())
            Row(verticalAlignment = Alignment.CenterVertically) {
                var copy by remember { mutableStateOf(false) }
                Box {
                    TurnAction(Icons.Filled.ContentCopy, "Copy") { copy = true }
                    DropdownMenu(expanded = copy, onDismissRequest = { copy = false }) {
                        DropdownMenuItem(text = { Text("Copy as Markdown") }, onClick = {
                            copy = false
                            clipboard.setText(AnnotatedString(item.text))
                        })
                        DropdownMenuItem(text = { Text("Copy as text") }, onClick = {
                            copy = false
                            clipboard.setText(AnnotatedString(plainText(item.text)))
                        })
                    }
                }
                Spacer(Modifier.weight(1f))
                Text(
                    clockTime(item.timeMs),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                )
            }
        }
        Role.THINKING -> Folded(
            label = "Thinking",
            summary = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        ) {
            Text(
                item.text,
                style = MaterialTheme.typography.bodyMedium,
                fontStyle = FontStyle.Italic,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = 24.dp, top = 4.dp),
            )
        }
        Role.TOOL -> ToolCall(item, e.result, cwd)
        Role.TOOL_RESULT -> {
            var open by remember(item.seq) { mutableStateOf(false) }
            Box(Modifier.fillMaxWidth().clickable { open = !open }) { Output(item, open) }
        }
        // Claude Code's summary for itself after a compaction: folded, as it is not the person's.
        Role.COMPACTION -> Folded(
            label = "Compaction summary",
            summary = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        ) {
            Markdown(item.text, Modifier.fillMaxWidth().padding(start = 24.dp, top = 4.dp))
        }
        Role.SYSTEM -> Caption(item.text)
        Role.DAEMON -> Caption(item.text.uppercase(), color = MaterialTheme.colorScheme.error)
        Role.TURN -> Text(
            item.text,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.End,
            modifier = Modifier.fillMaxWidth().padding(top = 2.dp, bottom = 6.dp),
        )
    }
}

/** Claude is on a turn: a turning star, how long since the prompt that began it and the
 *  tokens it has written since, as Claude Code counts them (phase item 30). Taken from the
 *  turn, not from when this was drawn, so scrolling it away and back does not start it over. */
@Composable
internal fun Working(v: OpenSession) {
    val turn by rememberInfiniteTransition(label = "working").animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(2400, easing = LinearEasing)),
        label = "turn",
    )
    var progress by remember { mutableStateOf(v.working()) }
    var now by remember { mutableStateOf(System.currentTimeMillis()) }
    LaunchedEffect(v) {
        while (true) {
            progress = v.working()
            now = System.currentTimeMillis()
            delay(1000)
        }
    }
    val label = progress?.let { p ->
        val took = uniffi.saarthi_core.elapsed((now - p.sinceMs).coerceAtLeast(0L).toULong())
        p.outputTokens?.let { "Working… $took · ↓ ${thousands(it)} tokens" } ?: "Working… $took"
    } ?: "Working…"
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
        Text(
            "✻",
            color = MaterialTheme.colorScheme.primary,
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.graphicsLayer { rotationZ = turn },
        )
        Spacer(Modifier.width(8.dp))
        Text(
            label,
            style = MaterialTheme.typography.bodyMedium,
            fontStyle = FontStyle.Italic,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** A prompt the hub took from here, before the transcript echoes it: one tick, and the
 *  node's note under it. */
@Composable
internal fun SentTurn(x: Sent) {
    Column(Modifier.fillMaxWidth()) {
        UserTurn(x.text, ticks = 1, timeMs = x.timeMs)
        x.note?.let {
            Text(
                it,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.End,
                modifier = Modifier.fillMaxWidth().padding(end = 8.dp, bottom = 4.dp),
            )
        }
    }
}

/** A prompt as a shell shows what was typed (ADR-0069): `❯` in the accent, the words, its
 *  time and ticks at the end, on a faint raised band. */
@Composable
private fun UserTurn(text: String, ticks: Int = 0, timeMs: Long? = null) {
    BoxWithConstraints(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Row(
            verticalAlignment = Alignment.Bottom,
            modifier = Modifier
                .fillMaxWidth()
                .background(Brush.horizontalGradient(listOf(Flame.S1, Color.Transparent)), RoundedCornerShape(4.dp))
                .padding(start = 8.dp, end = 4.dp, top = 7.dp, bottom = 7.dp),
        ) {
            Text("❯ ", fontFamily = Mono, fontWeight = FontWeight.Bold, color = Flame.Agents, style = MaterialTheme.typography.bodyLarge)
            // Photos the node saved and named in the text (ADR-0071) show as tags under it.
            val (words, images) = remember(text) { splitImages(text) }
            Column(Modifier.weight(1f, fill = false)) {
                if (words.isNotEmpty()) {
                    Text(
                        found(words),
                        style = MaterialTheme.typography.bodyLarge,
                        fontFamily = if (words.startsWith("! ")) Mono else FontFamily.Default,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                }
                // Each photo as this phone kept it when it sent it; one sent from elsewhere,
                // which it has no copy of, as a tag with its name.
                val dir = LocalPhotos.current
                if (images.isNotEmpty()) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(top = 6.dp).horizontalScroll(rememberScrollState())) {
                        for (path in images) SentPhoto(path.substringAfterLast('/').replace(Regex("^\\d+-\\d+-"), ""), dir)
                    }
                }
            }
            if (timeMs != null) {
                Text(
                    clockTime(timeMs),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                    modifier = Modifier.padding(start = 10.dp, end = if (ticks > 0) 4.dp else 0.dp),
                )
            }
            if (ticks > 0) {
                Icon(
                    if (ticks >= 2) Icons.Filled.DoneAll else Icons.Filled.Done,
                    contentDescription = if (ticks >= 2) "In the transcript" else "Sent",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                    modifier = Modifier.padding(bottom = 2.dp).size(14.dp),
                )
            }
        }
    }
}

/** Where the open session's sent photos are kept on this phone (ADR-0071). */
internal val LocalPhotos = androidx.compose.runtime.compositionLocalOf<java.io.File?> { null }

/** A photo in a sent prompt: its thumbnail from this phone's copy, opened full size on a
 *  tap; with no copy, its name as a tag. */
@Composable
private fun SentPhoto(name: String, dir: java.io.File?) {
    val file = dir?.let { java.io.File(it, name) }
    val image by androidx.compose.runtime.produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, file) {
        value = file?.takeIf { it.isFile }?.let { f ->
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                runCatching { android.graphics.BitmapFactory.decodeFile(f.path)?.asImageBitmap() }.getOrNull()
            }
        }
    }
    var open by remember { mutableStateOf(false) }
    val shown = image
    if (shown == null) {
        Text(
            "▣ $name",
            style = MonoMeta,
            color = Flame.Soft,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.background(Flame.S2, RoundedCornerShape(3.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
        )
        return
    }
    Image(
        shown,
        name,
        contentScale = ContentScale.Crop,
        modifier = Modifier
            .size(96.dp)
            .clip(RoundedCornerShape(4.dp))
            .border(1.dp, Flame.LineStrong, RoundedCornerShape(4.dp))
            .clickable { open = true },
    )
    if (open) {
        androidx.compose.ui.window.Dialog(
            onDismissRequest = { open = false },
            properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier.fillMaxSize().background(Color.Black).clickable { open = false },
            ) {
                Image(shown, name, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
            }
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

/** A small action under a turn: an icon and a word, quiet until tapped. */
@Composable
private fun TurnAction(icon: ImageVector, label: String, onClick: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClick = onClick).padding(horizontal = 6.dp, vertical = 4.dp),
    ) {
        Icon(icon, null, Modifier.size(14.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(label, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 4.dp))
    }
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

/** A labelled line that opens on a tap. */
@Composable
private fun Folded(label: String, summary: String?, tint: androidx.compose.ui.graphics.Color, content: @Composable () -> Unit) {
    var open by remember(label) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().clickable { open = !open }.padding(vertical = 2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("✻", color = tint, style = MaterialTheme.typography.bodySmall)
            Spacer(Modifier.width(8.dp))
            Text(label, style = MaterialTheme.typography.labelLarge, color = tint)
            summary?.let {
                Spacer(Modifier.width(8.dp))
                Text(it, style = MaterialTheme.typography.bodySmall, color = tint, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.weight(1f))
            Icon(if (open) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore, null, tint = tint, modifier = Modifier.size(18.dp))
        }
        if (open) content()
    }
}
