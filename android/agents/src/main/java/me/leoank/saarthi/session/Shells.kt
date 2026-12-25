package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.BackgroundTask
import uniffi.saarthi_core.Row
import uniffi.saarthi_core.SessionInfo

/** A shell's status as a mark and its colour. */
private fun shellMark(status: String): Pair<String, Color> = when (status) {
    "running" -> "●" to Flame.Core
    "completed" -> "✓" to Color(0xFF6FCF97)
    "failed" -> "✗" to Color(0xFFEB5757)
    "killed", "stopped" -> "■" to Color(0xFFF2C94C)
    else -> "○" to Flame.Dim
}

/** How long a shell has run, or ran: "running 4m", "ran 12s". */
private fun shellTook(t: BackgroundTask, now: Long): String {
    fun span(ms: Long): String {
        val s = (ms / 1000).coerceAtLeast(0)
        return when {
            s < 60 -> "${s}s"
            s < 3600 -> "${s / 60}m"
            else -> "${s / 3600}h ${"%02d".format(s % 3600 / 60)}m"
        }
    }
    return when {
        t.status == "running" && t.startedMs > 0 -> "running ${span(now - t.startedMs)}"
        t.endedMs > 0 && t.startedMs > 0 -> "ran ${span(t.endedMs - t.startedMs)}"
        else -> t.status
    }
}

/** Running first, then the latest started (phase PHS-20261214-rk9bm8 item 8). */
private fun shellOrder(tasks: List<BackgroundTask>): List<BackgroundTask> =
    tasks.sortedWith(compareBy<BackgroundTask> { it.status != "running" }.thenByDescending { it.startedMs })

/** The session's background shells in a line above the prompt bar (phase PHS-20261209-gmam6v
 *  item 17, made to say more in PHS-20261214-rk9bm8 item 8): the shell running longest, what
 *  it does and for how long, and how many more; a tap lists them. */
@Composable
internal fun ShellsStrip(tasks: List<BackgroundTask>, open: () -> Unit) {
    val running = shellOrder(tasks).filter { it.status == "running" }
    val ended = tasks.size - running.size
    val now = System.currentTimeMillis()
    val lead = running.minByOrNull { it.startedMs }
    val said = when {
        lead != null -> listOfNotNull(
            lead.description.ifEmpty { lead.command.lineSequence().firstOrNull().orEmpty() },
            shellTook(lead, now),
            (running.size - 1).takeIf { it > 0 }?.let { "+$it running" },
        ).joinToString(" · ")
        else -> if (ended == 1) "1 shell ended" else "$ended shells ended"
    }
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 3.dp)
            .clip(RoundedCornerShape(6.dp))
            .background(Flame.S1)
            .clickable(onClick = open)
            .semantics { contentDescription = "Background shells: $said" }
            .padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Text(if (lead != null) "●" else "○", fontFamily = Mono, fontSize = 11.sp, color = if (lead != null) Flame.Core else Flame.Dim)
        Spacer(Modifier.width(8.dp))
        Text(said, fontFamily = Mono, fontSize = 12.sp, color = Flame.Text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Text("all ›", fontFamily = Mono, fontSize = 12.sp, color = Flame.Dim)
    }
}

/** The session's background shells, running first (phase PHS-20261214-rk9bm8 item 8): each
 *  with what Claude said it does, its whole command, its status and how long it ran; one
 *  opened shows its command to copy and what it wrote, followed every few seconds while it
 *  runs, wrapped or not, and stops it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ShellsSheet(model: AgentsModel, s: SessionInfo, dismiss: () -> Unit) {
    var shown by remember { mutableStateOf<String?>(null) }
    ModalBottomSheet(
        onDismissRequest = dismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Flame.S0,
        shape = RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp),
    ) {
        val now = System.currentTimeMillis()
        Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 20.dp)) {
            val task = shown?.let { id -> s.backgroundTasks.find { it.id == id } }
            if (task == null) {
                val tasks = shellOrder(s.backgroundTasks)
                Text(
                    "Background shells · ${tasks.count { it.status == "running" }} running",
                    fontFamily = Mono, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = Flame.Text,
                )
                Spacer(Modifier.height(8.dp))
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    for (t in tasks) {
                        val running = t.status == "running"
                        val (mark, color) = shellMark(t.status)
                        Row(
                            verticalAlignment = Alignment.Top,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 4.dp)
                                .clip(RoundedCornerShape(6.dp))
                                .background(Flame.S1)
                                .clickable {
                                    shown = t.id
                                    model.loadTaskOutput(s, t.id)
                                }
                                .padding(10.dp),
                        ) {
                            Text(mark, fontFamily = Mono, fontSize = 13.sp, color = color)
                            Spacer(Modifier.width(10.dp))
                            Column(Modifier.weight(1f)) {
                                if (t.description.isNotEmpty()) {
                                    Text(t.description, style = MaterialTheme.typography.bodyMedium, color = Flame.Text)
                                }
                                if (t.command.isNotEmpty()) {
                                    // Whole, wrapped: up to eight lines here, all of it when opened.
                                    Text(t.command, fontFamily = Mono, fontSize = 11.sp, lineHeight = 15.sp, color = Flame.Soft, maxLines = 8, overflow = TextOverflow.Ellipsis)
                                }
                                Text(
                                    listOf(shellTook(t, now), relative(t.startedMs)).filter { it.isNotEmpty() }.joinToString(" · "),
                                    style = MaterialTheme.typography.bodySmall, color = if (running) Flame.Core else Flame.Dim,
                                    modifier = Modifier.padding(top = 2.dp),
                                )
                            }
                            if (running) {
                                TextButton(onClick = { model.stopTask(s, t.id) }) { Text("Stop", color = MaterialTheme.colorScheme.error) }
                            }
                        }
                    }
                }
            } else {
                val running = task.status == "running"
                val (mark, color) = shellMark(task.status)
                var wrap by remember { mutableStateOf(true) }
                // Followed while it runs.
                LaunchedEffect(task.id, running) {
                    while (running) {
                        delay(3_000)
                        model.loadTaskOutput(s, task.id, again = true)
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = { shown = null }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back to the shells", Modifier.size(18.dp)) }
                    Text(
                        task.description.ifEmpty { "Background shell" },
                        style = MaterialTheme.typography.titleSmall, color = Flame.Text, modifier = Modifier.weight(1f),
                    )
                }
                Text(
                    "$mark ${shellTook(task, now)}" + (if (running) " · following" else "") + " · started ${relative(task.startedMs)}",
                    fontFamily = Mono, fontSize = 12.sp, color = color, modifier = Modifier.padding(start = 12.dp),
                )
                if (task.command.isNotEmpty()) {
                    SelectionContainer {
                        Text(
                            task.command, fontFamily = Mono, fontSize = 11.sp, lineHeight = 15.sp, color = Flame.Soft,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(top = 8.dp)
                                .heightIn(max = 160.dp)
                                .verticalScroll(rememberScrollState())
                                .clip(RoundedCornerShape(4.dp))
                                .background(Flame.S1)
                                .padding(10.dp),
                        )
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 4.dp)) {
                    Text("What it wrote", style = MaterialTheme.typography.labelMedium, color = Flame.Dim, modifier = Modifier.weight(1f).padding(start = 4.dp))
                    TextButton(onClick = { wrap = !wrap }) { Text(if (wrap) "No wrap" else "Wrap") }
                    TextButton(onClick = { model.loadTaskOutput(s, task.id, again = true) }) { Text("Again") }
                    if (running) {
                        TextButton(onClick = { model.stopTask(s, task.id) }) { Text("Stop", color = MaterialTheme.colorScheme.error) }
                    }
                }
                val out = model.taskOutput
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 120.dp, max = 420.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(Flame.S1)
                        .padding(10.dp),
                ) {
                    when {
                        out == null -> Text("…", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
                        out.output.isEmpty() -> Text("(nothing yet)", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
                        else -> {
                            // From its end, as a terminal shows what is still coming.
                            val scroll = rememberScrollState()
                            LaunchedEffect(out) { scroll.scrollTo(scroll.maxValue) }
                            val inner = Modifier.verticalScroll(scroll).let { if (wrap) it else it.horizontalScroll(rememberScrollState()) }
                            SelectionContainer {
                                Column(inner) {
                                    if (out.truncated) Text("… its end only", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
                                    Text(out.output, fontFamily = Mono, fontSize = 11.sp, color = Flame.Soft, softWrap = wrap)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
