package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** What kind of thing a tool does, and its sign: main's `ToolKind`, by name and by which tools are of
 *  which. Where the core says it with each call, this goes. */
internal enum class ToolKind(val sign: String) {
    Shell("shell"), Read("read"), Edit("edit"), Write("write"), Search("find"), Fetch("web"), Agent("agent"), Todo("todo"), Ask("question"), Other("tool"),
}

internal fun toolKind(tool: String): ToolKind = when (tool) {
    "Bash" -> ToolKind.Shell
    "Read" -> ToolKind.Read
    "Edit", "MultiEdit", "NotebookEdit" -> ToolKind.Edit
    "Write" -> ToolKind.Write
    "Glob", "Grep", "ToolSearch" -> ToolKind.Search
    "WebFetch", "WebSearch" -> ToolKind.Fetch
    "Agent", "Task" -> ToolKind.Agent
    "TodoWrite" -> ToolKind.Todo
    "AskUserQuestion" -> ToolKind.Ask
    else -> ToolKind.Other
}

/** The line down an opened stretch, on the signs' line (docs/design, *Steps*): it comes from the row over
 *  this one ([over]), leaves room for this one's sign, whose text is on the baseline [first], and goes on
 *  to the next ([under]). */
internal fun Modifier.thread(over: Boolean, under: Boolean, first: Dp, color: Color): Modifier = drawBehind {
    val grown = grown()
    val x = Guide.Sign.toPx()
    val y = first.toPx() * grown - 5.sp.toPx()
    val room = 11.dp.toPx() * grown
    val one = 1.dp.toPx()
    if (over && y - room > 0) drawLine(color, Offset(x, 0f), Offset(x, y - room), one)
    if (under) drawLine(color, Offset(x, y + room), Offset(x, size.height), one)
}
