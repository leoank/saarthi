package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.BackgroundTask
import uniffi.saarthi_core.SessionInfo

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

/** The session's background shells, running first (phase PHS-20261214-rk9bm8 item 8): each with what Claude
 *  said it does, its command and how long it ran; one that is opened shows its command to copy and what it
 *  wrote, followed every few seconds while it runs, and stops it. */
@Composable
internal fun ShellsSheet(model: AgentsModel, s: SessionInfo, dismiss: () -> Unit) {
    var shown by remember { mutableStateOf<String?>(null) }
    var stopping by remember { mutableStateOf<BackgroundTask?>(null) }
    val task = shown?.let { id -> s.backgroundTasks.find { it.id == id } }
    val now = System.currentTimeMillis()
    val p = paint
    Sheet(dismiss) {
        if (task == null) {
            val tasks = shellOrder(s.backgroundTasks)
            Headline(Pane.Shells, Modifier.padding(top = 34.dp, bottom = 10.dp), english = "background", note = "${tasks.count { it.status == "running" }}")
            LazyColumn(Modifier.weight(1f, fill = false), contentPadding = PaddingValues(bottom = 16.dp)) {
                items(tasks, key = { it.id }) { t ->
                    Lines(Modifier.press("What it wrote") { shown = t.id; model.loadTaskOutput(s, t.id) }, foot = 15.dp, hang = true) {
                        Line(Modifier.step(25.dp), sign = { Stands(t.status) }, end = { Words(shellTook(t, now).removePrefix("running "), color = p.textDim) }) { Words(t.description.ifEmpty { "a shell" }, strong = true, lines = 2) }
                        if (t.command.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(t.command, color = p.textSoft, lines = 4) }
                    }
                }
            }
            return@Sheet
        }
        val running = task.status == "running"
        // Followed while it runs.
        LaunchedEffect(task.id, running) {
            while (running) {
                delay(3_000)
                model.loadTaskOutput(s, task.id, again = true)
            }
        }
        Lines(Modifier.press("Back to the shells") { shown = null }, foot = 9.dp, hang = true) {
            Line(Modifier.step(34.dp), sign = { GlyphSign("back", p.text) }) { Words(task.description.ifEmpty { "a shell" }, strong = true, lines = 2) }
            Line(Modifier.step(20.dp), sign = { Stands(task.status) }) { Words(shellTook(task, now), color = p.textDim) }
        }
        // As a terminal has it, sideways or wrapped by the app's own choice.
        SelectionContainer { Column(Modifier.heightIn(max = 160.dp).verticalScroll(rememberScrollState())) { if (task.command.isNotEmpty()) Lines { CodeBlock(task.command, Modifier.step(15.dp), color = p.textSoft) } } }
        Lines(foot = 9.dp) { Line(Modifier.step(33.dp), end = { Quiet(if (LocalWrap.current.on) "wrapped" else "unwrapped", "Wrap long lines or not", onClick = LocalWrap.current.toggle) }) { Words(if (model.taskOutput?.truncated == true) "the end of what it wrote" else "what it wrote", color = p.textDim) } }
        val out = model.taskOutput
        val scroll = rememberScrollState()
        LaunchedEffect(out) { scroll.scrollTo(scroll.maxValue) }
        SelectionContainer(Modifier.weight(1f, fill = false)) {
            Column(Modifier.heightIn(min = 120.dp).verticalScroll(scroll)) {
                if (out == null || out.output.isEmpty()) Lines { Line(Modifier.step(20.dp)) { Words(if (out == null) "one moment" else "nothing yet", color = p.textDim) } }
                else Lines { CodeBlock(out.output, Modifier.step(15.dp), color = p.textSoft) }
            }
        }
        if (running) Acts(Modifier.padding(top = 8.dp, bottom = 8.dp)) { Ask("stop it", Weight.End) { stopping = task } }
    }
    stopping?.let { t ->
        AsksFirst("stop this shell?", "${t.description.ifEmpty { "It" }} ends where it is; the session goes on.", keep = "let it run", go = "stop it", dismiss = { stopping = null }) {
            stopping = null
            model.stopTask(s, t.id)
        }
    }
}
