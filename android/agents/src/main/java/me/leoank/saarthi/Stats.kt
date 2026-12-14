package me.leoank.saarthi

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.StatsGroupInfo
import uniffi.saarthi_core.StatsSplitInfo

/** What the screen groups by, as the hub names it, and how it says it. */
private val GROUPINGS = listOf("label:project" to "Project", "account" to "Account", "model" to "Model", "node" to "Machine", "directory" to "Folder")
private val PERIODS = listOf(7L to "7 days", 30L to "30 days", 90L to "90 days", 0L to "All time")

/** Tokens as people read them: 950, 12k, 4.2M, 1.8G. */
private fun amount(n: ULong): String {
    val v = n.toDouble()
    return when {
        v < 1e3 -> n.toString()
        v < 1e6 -> "%.0fk".format(v / 1e3)
        v < 1e9 -> "%.1fM".format(v / 1e6)
        else -> "%.1fG".format(v / 1e9)
    }
}

/** A span as people read it: 45s, 12m, 3h 05m. */
private fun spanOf(ms: Long): String {
    val s = (ms / 1000).coerceAtLeast(0)
    return when {
        s < 60 -> "${s}s"
        s < 3600 -> "${s / 60}m"
        else -> "${s / 3600}h %02dm".format(s % 3600 / 60)
    }
}

/** Usage and time over a period by project (a session's `project` label), account, model,
 *  machine or folder (ADR-0088): what each used, under which accounts and models, how many
 *  turns it took and how long the agent worked on its own. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun StatsScreen(model: AgentsModel, snackbar: SnackbarHostState, back: () -> Unit) {
    var by by rememberSaveable { mutableStateOf(GROUPINGS[0].first) }
    var days by rememberSaveable { mutableStateOf(30L) }
    var open by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(by, days) { model.loadStats(by, days) }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Statistics") },
                navigationIcon = { IconButton(onClick = back) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        LazyColumn(
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxSize().padding(padding),
        ) {
            item {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(PERIODS) { (d, label) -> FilterChip(selected = d == days, onClick = { days = d }, label = { Text(label) }) }
                }
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(GROUPINGS) { (g, label) -> FilterChip(selected = g == by, onClick = { by = g; open = null }, label = { Text(label) }) }
                }
                if (model.statsLoading) LinearProgressIndicator(Modifier.fillMaxWidth().padding(vertical = 4.dp))
            }
            val stats = model.stats
            if (stats == null) {
                if (!model.statsLoading) item { Empty("No statistics", "The hub keeps them from the sessions it records.") }
                return@LazyColumn
            }
            if (stats.groups.isEmpty()) item { Empty("Nothing used", "No session answered in this period.") }
            items(stats.groups, key = { it.key }) { g ->
                val name = g.key.ifEmpty { if (by.startsWith("label:")) "No ${by.removePrefix("label:")} label" else "Unknown" }
                GroupCard(g, name, stats.total.output, expanded = open == g.key) { open = if (open == g.key) null else g.key }
            }
            item {
                val t = stats.total
                Text(
                    "Altogether: ${t.sessions} sessions, ${t.turns} turns in ${spanOf(t.activeMs)} of work, ${amount(t.output)} tokens out. " +
                        "Tap a group for its accounts, models and turns. Label a session from its About sheet; " +
                        "sessions without a project label are grouped apart.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 8.dp, start = 4.dp, end = 4.dp),
                )
            }
        }
    }
}

@Composable
private fun GroupCard(g: StatsGroupInfo, name: String, allOutput: ULong, expanded: Boolean, toggle: () -> Unit) {
    Card(
        Modifier.fillMaxWidth().clickable(onClick = toggle),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(Modifier.padding(16.dp)) {
            Text(name, style = MaterialTheme.typography.titleMedium)
            Text(
                "${g.sessions} sessions · ${g.turns} turns · ${spanOf(g.activeMs)} of work",
                style = MaterialTheme.typography.bodyMedium,
            )
            Text(
                "${amount(g.output)} out · ${amount(g.input + g.cacheWrite)} in · ${amount(g.cacheRead)} read from the cache",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            val share = if (allOutput == 0uL) 0f else (g.output.toDouble() / allOutput.toDouble()).toFloat()
            LinearProgressIndicator(progress = { share }, modifier = Modifier.fillMaxWidth().padding(top = 8.dp))
            if (expanded) {
                fun splits(v: List<StatsSplitInfo>): String = v.joinToString(" · ") { s ->
                    val pct = if (g.output == 0uL) 0 else (s.output.toDouble() * 100 / g.output.toDouble()).toInt()
                    "${s.key.ifEmpty { "?" }.removePrefix("claude-")} $pct%"
                }
                @Composable
                fun row(label: String, value: String) {
                    if (value.isBlank()) return
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp)) {
                        Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(end = 8.dp).fillMaxWidth(0.3f))
                        Text(value, style = MaterialTheme.typography.bodySmall)
                    }
                }
                row("Accounts", splits(g.byAccount))
                row("Models", splits(g.byModel))
                row("Effort", splits(g.byEffort))
                row(
                    "Turns",
                    "${spanOf(g.turnMsP50)} at the median, ${spanOf(g.turnMsP90)} at the 90th, ${spanOf(g.turnMsMax)} the longest; " +
                        "${spanOf(g.wallMs)} from first to last answer",
                )
                row(
                    "On its own",
                    "a long turn (90th) ran ${g.turnMessagesP90} API calls and ${g.turnToolUsesP90} tool calls and wrote ${amount(g.turnOutputP90)}; " +
                        "${g.toolUses} tool calls in all",
                )
                if (g.subagentOutput > 0uL) row("Subagents", "${amount(g.subagentOutput)} of the output")
            }
        }
    }
}
