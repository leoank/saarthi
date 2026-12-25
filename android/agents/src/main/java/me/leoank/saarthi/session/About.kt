package me.leoank.saarthi

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import uniffi.saarthi_core.Row
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.modelName

/** Everything known about a session on one sheet (phase PHS-20261117-f22kxe item 19): what
 *  it is and where, what it runs on, what it has used, and what the hub holds of it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AboutSheet(model: AgentsModel, v: OpenSession, s: SessionInfo, node: String, ended: Boolean, dismiss: () -> Unit, copyId: () -> Unit) {
    // Its usage by account, asked for each time the sheet opens (phase item 21).
    LaunchedEffect(s.nodeId, s.id) { model.loadUsageByAccount(s.nodeId, s.id) }
    var pickAccount by remember { mutableStateOf(false) }
    var editLabels by remember { mutableStateOf(false) }
    if (editLabels) {
        var text by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { editLabels = false },
            title = { Text("Labels") },
            text = {
                Column {
                    Text(
                        "key=value sets a label, -key takes one off; project=… groups it in Statistics. " +
                            "Now: " + s.labels.toSortedMap().entries.joinToString(" ") { "${it.key}=${it.value}" }.ifEmpty { "none" },
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(bottom = 8.dp),
                    )
                    OutlinedTextField(value = text, onValueChange = { text = it }, singleLine = true, placeholder = { Text("project=saarthi") })
                }
            },
            confirmButton = { TextButton(onClick = { if (model.setLabels(s, text)) editLabels = false }) { Text("Set") } },
            dismissButton = { TextButton(onClick = { editLabels = false }) { Text("Cancel") } },
        )
    }
    if (pickAccount) {
        AlertDialog(
            onDismissRequest = { pickAccount = false },
            title = { Text("Run under") },
            text = {
                Column {
                    Text(
                        if (ended) "It resumes under the account you pick."
                        else "Its next request goes under the account you pick, with no restart. That account writes the conversation to its cache once.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(bottom = 8.dp),
                    )
                    for (t in model.conn.claudeTokens) {
                        val now = t.name == s.claudeToken
                        TextButton(
                            onClick = { pickAccount = false; if (!now) model.switchAccount(s, t.name) },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(t.name + if (now) "  · now" else "", modifier = Modifier.fillMaxWidth())
                        }
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { pickAccount = false }) { Text("Cancel") } },
        )
    }
    ModalBottomSheet(onDismissRequest = dismiss) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
        ) {
            Text(s.title(), style = MaterialTheme.typography.titleLarge)
            @Composable
            fun section(name: String) = Text(
                name,
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(top = 18.dp, bottom = 4.dp),
            )
            @Composable
            fun row(label: String, value: String, onClick: (() -> Unit)? = null) {
                if (value.isBlank()) return
                Row(
                    Modifier
                        .fillMaxWidth()
                        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
                        .padding(vertical = 4.dp),
                ) {
                    Text(label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.width(120.dp))
                    Text(value, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                }
            }
            val days = java.time.format.DateTimeFormatter.ofPattern("d MMM yyyy, HH:mm")
            fun at(ms: Long) = days.format(java.time.Instant.ofEpochMilli(ms).atZone(java.time.ZoneId.systemDefault()))

            section("Session")
            row("Agent", "Claude Code")
            model.modelOf(s)?.let { m -> row("Model", listOf(m.label, effortLabel(m.effort)).filter { it.isNotEmpty() }.joinToString(" · ")) }
            row("Machine", listOfNotNull(node, model.conn.node(s.nodeId)?.tailnet?.let(::netLabel), s.profile.ifEmpty { null }?.let { "profile $it" }).joinToString(" · "))
            row("Folder", s.cwd)
            row("Repository", listOf(s.repo(), s.gitBranch.takeIf { it != "HEAD" }.orEmpty()).filter { it.isNotBlank() }.joinToString(" / "))
            row(
                "Started from",
                when {
                    s.spawned -> "the app (headless)"
                    s.wrapped -> "a terminal, under saarthi run"
                    else -> "a terminal, plain claude"
                },
            )
            s.launchedBy.takeIf { it.isNotEmpty() && !it.startsWith("node:") }?.let { row("Launched by", uniffi.saarthi_core.launcherLabel(it, model.conn.you)) }
            // Moved to another of the hub's accounts (ADR-0086): a running session under one
            // from its next request, an ended one from its next resume.
            val movable = model.conn.claudeTokens.isNotEmpty() && (ended || s.claudeToken.isNotEmpty())
            row(
                "Account",
                s.claudeToken.ifEmpty { "the machine's own login" } + if (movable) "  (tap to move)" else "",
                onClick = if (movable) ({ pickAccount = true }) else null,
            )
            // Labels (ADR-0088): an app's, a rule's for its folder, or set here; `project`
            // groups it in Statistics.
            row(
                "Labels",
                s.labels.toSortedMap().entries.joinToString(" · ") { "${it.key}=${it.value}" }.ifEmpty { "none" } + "  (tap to change)",
                onClick = { editLabels = true },
            )
            row("Continues", s.parentId)
            row("Started", at(s.startedMs))
            s.endedMs?.let { row("Ended", at(it)) } ?: row("Status", if (ended) "ended" else "running")
            row("Session id", s.id + "  (tap to copy)", onClick = copyId)

            section("Usage")
            model.contextOf(s)?.takeIf { it.maxTokens > 0uL }?.let {
                row("Context", "${(it.usedTokens.toDouble() * 100 / it.maxTokens.toDouble()).roundToInt()}% · ${thousands(it.usedTokens)} of ${thousands(it.maxTokens)} tokens")
            }
            // By the accounts that served it (phase item 21): a switch midway shows as two.
            for (g in model.usageByAccount["${s.nodeId}/${s.id}"].orEmpty()) {
                row(
                    "Under ${g.key}",
                    "${thousands(g.input + g.cacheRead + g.cacheWrite)} in · ${thousands(g.output)} out · ${g.messages} messages",
                )
            }
            // A `<synthetic>` entry (Claude Code's own error notices) used nothing.
            val usage = v.usage.filterNot { it.model.startsWith("<") }
            if (usage.isEmpty()) row("Tokens", "none counted yet")
            for (u in usage) {
                row(
                    modelName(u.model),
                    "${thousands(u.inputTokens)} in · ${thousands(u.outputTokens)} out · ${thousands(u.cacheReadTokens)} cache read · " +
                        "${thousands(u.cacheWriteTokens)} cache write · ${u.messages} messages" +
                        (if (u.costUsd > 0.0) " · ${dollars(u.costUsd)}" else ""),
                )
            }
            val cost = usage.sumOf { it.costUsd }
            if (usage.size > 1 && cost > 0.0) row("Total", dollars(cost))
            model.queueOf(s).size.takeIf { it > 0 }?.let { row("Queued", "$it prompts waiting for the turn to end") }
            Text(
                "Counted once per message by the daemon, subagents included; the cost is an estimate from list prices.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 4.dp),
            )

            section("On the hub")
            val about = model.about
            if (about == null) row("Stored", "…")
            else {
                row("Stored", "${thousands(about.events)} events · ${bytes(about.bytes)} · ${thousands(about.transcriptLines)} transcript lines")
                if (about.firstMs > 0) row("Between", "${at(about.firstMs)} and ${at(about.lastMs)}")
            }
        }
    }
}

/** A size as people read it: "812 KB", "12.4 MB". */
private fun bytes(n: ULong): String {
    val b = n.toDouble()
    return when {
        b < 1024 -> "${n} B"
        b < 1024 * 1024 -> "${(b / 1024).roundToInt()} KB"
        b < 1024.0 * 1024 * 1024 -> "%.1f MB".format(b / 1024 / 1024)
        else -> "%.2f GB".format(b / 1024 / 1024 / 1024)
    }
}
