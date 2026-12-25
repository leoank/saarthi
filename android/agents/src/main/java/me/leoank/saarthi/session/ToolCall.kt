package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Terminal
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Row
import uniffi.saarthi_core.isEditTool
import uniffi.saarthi_core.toolVerb

private fun toolIcon(tool: String): ImageVector = when (tool) {
    "Bash", "Monitor" -> Icons.Filled.Terminal
    "Edit", "Write", "NotebookEdit", "MultiEdit" -> Icons.Filled.Edit
    "Read", "Grep", "Glob", "ToolSearch" -> Icons.Filled.Search
    "WebFetch", "WebSearch" -> Icons.Filled.Language
    else -> Icons.Filled.Build
}

/** "Bash  cargo test" with its output folded to one line: the count of lines, or the
 *  error's first line; a tap opens the output and the call's detail. A tool's verb and
 *  whether it edits come from the core, as the terminal says them too. */
@Composable
internal fun ToolCall(call: Item, result: Item?, cwd: String) {
    // The diff Claude Code computed for the files the call changed shows at once, as the
    // terminal does; without one, an edit's own old and new text or a multi-line command
    // (the file being written, usually) shows instead. Everything else folds until tapped.
    val diff = result?.diff
    val script = call.tool == "Bash" && call.detail?.contains('\n') == true
    var open by remember(call.seq) { mutableStateOf(diff == null && (isEditTool(call.tool) || script)) }
    // A path under the session's directory reads better without it.
    val headline = call.text.removePrefix(cwd.trimEnd('/') + "/")
    // A long call (a `git commit -m` with its message) shows its first lines until tapped.
    val more = result != null || call.detail != null || headline.length > 80
    Column(
        Modifier
            .fillMaxWidth()
            .clickable(enabled = more) { open = !open }
            .padding(vertical = 2.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Icon(
                toolIcon(call.tool), null,
                tint = MaterialTheme.colorScheme.secondary,
                modifier = Modifier.padding(top = 2.dp).size(16.dp),
            )
            Spacer(Modifier.width(8.dp))
            Text(toolVerb(call.tool), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.secondary)
            Spacer(Modifier.width(8.dp))
            Text(
                headline,
                fontFamily = Mono,
                style = MaterialTheme.typography.bodySmall,
                maxLines = if (open) Int.MAX_VALUE else 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(top = 2.dp),
            )
            if (more) {
                Icon(
                    if (open) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore, null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
        if (diff != null) DiffBlock(diff, headline, Modifier.padding(start = 24.dp), cwd = cwd)
        if (open) call.detail?.let {
            when {
                isEditTool(call.tool) && diff == null -> DiffBlock(it, headline, Modifier.padding(start = 24.dp))
                isEditTool(call.tool) -> {}
                script -> ScriptBlock(it, headline, Modifier.padding(start = 24.dp))
                // Its questions as asked, as JSON in the core's detail: listed with their options.
                call.tool == "AskUserQuestion" -> CodeBlock(
                    uniffi.saarthi_core.questionsOf(it).joinToString("\n\n") { q ->
                        (if (q.header.isEmpty()) q.question else "${q.header}: ${q.question}") +
                            q.options.mapIndexed { i, o -> "\n  ${i + 1}. $o" }.joinToString("")
                    },
                    Modifier.padding(start = 24.dp),
                )
                else -> CodeBlock(it, Modifier.padding(start = 24.dp))
            }
        }
        if (result != null) Output(result, open && !isEditTool(call.tool) && diff == null)
    }
}

/** A long command shown as the terminal does: the first lines; a tap shows it whole. */
@Composable
private fun ScriptBlock(text: String, title: String, modifier: Modifier = Modifier) {
    var full by remember(text) { mutableStateOf(false) }
    val lines = remember(text) { text.lines() }
    val shown = if (lines.size <= SHORT_LINES) lines else lines.take(FIRST_LINES)
    Column(modifier.clickable { full = true }) {
        CodeBlock(shown.joinToString("\n"))
        if (shown.size < lines.size) MoreLines(lines.size - shown.size)
    }
    if (full) FullScreen(title, lines, close = { full = false }) { Mono(it, MaterialTheme.colorScheme.onSurface) }
}

/** A diff longer than this shows its first lines, the rest full screen. */
private const val SHORT_LINES = 18
private const val FIRST_LINES = 15

/** Removed lines red, added lines green, as the terminal shows an edit; a `=== path` line
 *  names the file (relative to the session's directory), an `@@` line a hunk. A long one
 *  shows its first lines; a tap opens it whole, full screen. */
@Composable
private fun DiffBlock(text: String, title: String, modifier: Modifier = Modifier, cwd: String = "") {
    var full by remember(text) { mutableStateOf(false) }
    val lines = remember(text) { text.lines() }
    val shown = if (lines.size <= SHORT_LINES) lines else lines.take(FIRST_LINES)
    val wrap = LocalWrap.current.on
    Column(
        modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh, RoundedCornerShape(8.dp))
            .clickable { full = true }
            .padding(10.dp),
    ) {
        Column(Modifier.scrollUnlessWrapped(wrap)) {
            for (line in shown) DiffLine(line, cwd)
        }
        if (shown.size < lines.size) MoreLines(lines.size - shown.size)
    }
    if (full) {
        // The file, when the diff covers one, else the call's own headline.
        val file = lines.filter { it.startsWith("=== ") }
            .map { it.removePrefix("=== ").removePrefix(cwd.trimEnd('/') + "/") }
        val name = when (file.size) {
            0 -> title
            1 -> file[0]
            else -> "${file[0]} and ${file.size - 1} more"
        }
        FullScreen(name, lines, close = { full = false }) { DiffLine(it, cwd) }
    }
}

@Composable
private fun DiffLine(line: String, cwd: String) {
    val header = line.startsWith("=== ")
    Mono(
        if (header) line.removePrefix("=== ").removePrefix(cwd.trimEnd('/') + "/") else line,
        when {
            header -> MaterialTheme.colorScheme.secondary
            line.startsWith("@@") -> MaterialTheme.colorScheme.onSurfaceVariant
            line.startsWith("-") -> MaterialTheme.colorScheme.error
            line.startsWith("+") -> Flame.Ok
            else -> MaterialTheme.colorScheme.onSurface
        },
        header,
    )
}

/** One line of code or diff, wrapped or not as the app-wide choice says. */
@Composable
private fun Mono(text: String, color: Color, header: Boolean = false) {
    Text(
        text,
        fontFamily = Mono,
        style = if (header) MaterialTheme.typography.labelLarge else MaterialTheme.typography.bodySmall,
        softWrap = LocalWrap.current.on,
        color = color,
        modifier = if (header) Modifier.padding(top = 4.dp) else Modifier,
    )
}

@Composable
private fun MoreLines(n: Int) {
    Text(
        "… $n more lines · tap to see all",
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(top = 4.dp),
    )
}

/** A diff or a script whole, full screen, one list row per line so a long one scrolls
 *  smoothly; the wrap toggle is in its bar too. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FullScreen(title: String, lines: List<String>, close: () -> Unit, line: @Composable (String) -> Unit) {
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = { IconButton(onClick = close) { Icon(Icons.Filled.Close, "Close") } },
                    actions = { WrapButton() },
                )
            },
        ) { padding ->
            Box(Modifier.fillMaxSize().padding(padding).scrollUnlessWrapped(LocalWrap.current.on)) {
                LazyColumn(Modifier.fillMaxHeight(), contentPadding = PaddingValues(16.dp)) {
                    items(lines) { line(it) }
                }
            }
        }
    }
}

/** A tool's output: folded to "⎿ 12 lines" (or the error's first line), open as a block. */
@Composable
internal fun Output(result: Item, open: Boolean) {
    val text = result.text.trim()
    val lines = if (text.isEmpty()) 0 else text.count { it == '\n' } + 1
    val color = if (result.error) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.padding(start = 24.dp)) {
        if (!open) {
            val summary = when {
                text.isEmpty() -> "no output"
                result.error -> "error · " + text.lineSequence().first()
                lines == 1 && text.length <= 60 -> text
                lines == 1 -> "1 line"
                else -> "$lines lines"
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("⎿", style = MaterialTheme.typography.bodySmall, color = color)
                Spacer(Modifier.width(6.dp))
                Text(
                    summary,
                    fontFamily = Mono,
                    style = MaterialTheme.typography.bodySmall,
                    color = color,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        } else if (text.isNotEmpty()) {
            Text(
                found(text),
                fontFamily = Mono,
                style = MaterialTheme.typography.bodySmall,
                color = color,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 4.dp)
                    .background(MaterialTheme.colorScheme.surfaceContainerLow, RoundedCornerShape(8.dp))
                    .padding(8.dp)
                    .scrollUnlessWrapped(LocalWrap.current.on),
                softWrap = LocalWrap.current.on,
            )
        }
    }
}
