package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import uniffi.saarthi_core.StatsGroupInfo
import uniffi.saarthi_core.StatsSplitInfo

/** What usage is counted by, as the hub names it, and how it is said. */
private val GROUPINGS = listOf("label:project" to "project", "account" to "account", "model" to "model", "node" to "machine", "directory" to "folder")
private val PERIODS = listOf(7L to "7 days", 30L to "30", 90L to "90", 0L to "all")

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

/** A span as people read it: 45 s, 12 min, 3 h 05 min. */
private fun spanOf(ms: Long): String {
    val s = (ms / 1000).coerceAtLeast(0)
    return when {
        s < 60 -> "$s s"
        s < 3600 -> "${s / 60} min"
        else -> "${s / 3600} h %02d min".format(s % 3600 / 60)
    }
}

/** Usage and time over a period by project (a session's `project` label), account, model, machine or
 *  folder (ADR-0088): the sum, then what each used with its share as a line, and on a tap what the hub
 *  knows of it: under it, or with room ([wide]) beside the list. */
@Composable
fun StatsScreen(model: AgentsModel, snackbar: SnackbarHostState, back: () -> Unit, wide: Boolean = false) {
    var by by rememberSaveable { mutableStateOf(GROUPINGS[0].first) }
    var days by rememberSaveable { mutableStateOf(30L) }
    var open by remember { mutableStateOf<String?>(null) }
    var choosing by remember { mutableStateOf(false) }
    LaunchedEffect(by, days) { model.loadStats(by, days) }
    val p = paint
    val stats = model.stats
    fun name(g: StatsGroupInfo) = if (by == "directory" && g.key.isNotEmpty()) short(g.key) else g.key.ifEmpty { if (by.startsWith("label:")) "without a ${by.removePrefix("label:")}" else "not known" }
    val beside = if (wide) stats?.groups?.let { all -> all.firstOrNull { it.key == open } ?: all.firstOrNull() } else null
    Row(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f)) { Half(alone = beside == null) {
            Column(Modifier.fillMaxSize()) {
                PageHead("usage", Pane.Usage, back)
                LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 24.dp)) {
                    item(key = "span") {
                        Row(Modifier.padding(horizontal = Guide.Margin - Guide.Bearing), horizontalArrangement = Arrangement.spacedBy(17.dp)) {
                            for ((d, said) in PERIODS) Quiet(said, null, Modifier.padding(vertical = 14.dp), on = d == days) { days = d }
                        }
                        Pick("project", "by", GROUPINGS.first { it.first == by }.second) { choosing = true }
                    }
                    if (stats == null || stats.groups.isEmpty()) {
                        item(key = "none") { Lines { Line(Modifier.step(31.dp)) { Words(if (model.statsLoading) "one moment" else if (stats == null) "The hub keeps this from the sessions it records." else "No session answered in this time.", color = p.textDim, lines = 3) } } }
                        return@LazyColumn
                    }
                    item(key = "sum") {
                        val t = stats.total
                        @Composable
                        fun sum(a: String, an: String, b: String, bn: String) = Words(buildAnnotatedString {
                            for ((v, w) in listOf(a to an, b to bn)) { withStyle(SpanStyle(color = p.text, fontWeight = FontWeight.SemiBold)) { append(v) }; append(w) }
                        }, color = p.textSoft, lines = 2)
                        Lines(foot = 13.dp) {
                            Line(Modifier.step(31.dp)) { sum("${t.sessions}", " sessions, ", "${t.turns}", " turns") }
                            Line(Modifier.step(20.dp)) { sum(spanOf(t.activeMs), " of work, ", amount(t.output), " tokens written") }
                        }
                    }
                    items(stats.groups, key = { it.key }) { g ->
                        val here = beside?.key == g.key
                        val under = !wide && open == g.key
                        Column(Modifier.press(if (under) "Fold it" else "What is known of it") { open = if (under) null else g.key }) {
                            val share = if (stats.total.output == 0uL) 0f else (g.output.toDouble() / stats.total.output.toDouble()).toFloat()
                            Lines(foot = 7.dp, hang = here) {
                                Line(Modifier.step(27.dp), sign = if (here) ({ SignMark(Sign.Here) }) else null, end = { Words(amount(g.output), strong = true) }) {
                                    Row {
                                        // What has a seal has it here too.
                                        val kind = when (by) { "account" -> SealKind.Account; "node" -> SealKind.Machine; else -> null }
                                        if (kind != null && g.key.isNotEmpty()) Seal(g.key, 18.dp, Modifier.padding(start = Guide.Bearing, end = 7.dp).beside().alignByBaseline(), kind = kind)
                                        Words(name(g), Modifier.alignByBaseline(), strong = true)
                                    }
                                }
                                Line(Modifier.step(20.dp), end = { Words("${(share * 100).roundToInt()}%", color = p.textDim) }) { Words("${spanOf(g.activeMs)}, ${g.turns} turn" + if (g.turns == 1u) "" else "s", color = p.textDim) }
                            }
                            Spacer(Modifier.fillMaxWidth().padding(horizontal = Guide.Margin).padding(bottom = 9.dp).height(3.dp).drawBehind {
                                drawRect(p.rule)
                                drawRect(p.run, size = Size(size.width * share, size.height))
                            })
                            if (under) Known(g)
                        }
                    }
                }
                Notices(snackbar)
            }
        } }
        if (beside != null) {
            Box(Modifier.width(1.dp).fillMaxHeight().background(p.rule))
            Box(Modifier.weight(1f)) { Half {
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                    Lines(foot = 9.dp) {
                        Line(Modifier.step(34.dp), end = { Words(amount(beside.output), strong = true) }) { Words(name(beside), strong = true, lines = 2) }
                        Line(Modifier.step(20.dp)) { Words("${spanOf(beside.activeMs)} in ${beside.sessions} session" + if (beside.sessions == 1u) "" else "s", color = p.textDim) }
                    }
                    Known(beside)
                }
            } }
        }
    }
    if (choosing) ChoiceSheet(Pane.Usage, "counted by", GROUPINGS.map { Triple(it.first, it.second, "") }, by, { choosing = false }) { by = it; open = null }
}

/** All the hub knows of one of them. */
@Composable
private fun Known(g: StatsGroupInfo) {
    fun splits(v: List<StatsSplitInfo>): String = v.joinToString(", ") { s ->
        "${s.key.ifEmpty { "own login" }.removePrefix("claude-")} ${if (g.output == 0uL) 0 else (s.output.toDouble() * 100 / g.output.toDouble()).roundToInt()}%"
    }
    Column(Modifier.padding(bottom = 16.dp)) {
        Told("accounts", splits(g.byAccount))
        Told("models", splits(g.byModel))
        Told("effort", splits(g.byEffort))
        Told("a turn", "${spanOf(g.turnMsP50)} in the middle, nine in ten under ${spanOf(g.turnMsP90)}, the longest ${spanOf(g.turnMsMax)}")
        Told("on its own", "nine turns in ten stay under ${g.turnToolUsesP90} calls and ${amount(g.turnOutputP90)} tokens; ${g.toolUses} calls in all")
        if (g.subagentOutput > 0uL) Told("agents", "${amount(g.subagentOutput)} of what was written")
        Told("tokens", "${amount(g.output)} written, ${amount(g.input + g.cacheWrite)} read, ${amount(g.cacheRead)} from the cache")
        Told("time", "${spanOf(g.wallMs)} from the first answer to the last")
    }
}
