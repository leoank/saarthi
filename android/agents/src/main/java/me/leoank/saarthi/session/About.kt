package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.roundToInt
import uniffi.saarthi_core.runsUnder
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.dollars
import uniffi.saarthi_core.harnessWord
import uniffi.saarthi_core.launcherLabel
import uniffi.saarthi_core.modelName
import uniffi.saarthi_core.sessionWorking
import uniffi.saarthi_core.shortPath
import uniffi.saarthi_core.thousands

/** Everything known about a session on one sheet (phase PHS-20261117-f22kxe item 19; docs/design, *About a
 *  session*): the session itself, what it runs with and can be changed, what it has used, and what the hub
 *  holds of it. */
@Composable
internal fun AboutSheet(model: AgentsModel, v: OpenSession, s: SessionInfo, node: String, ended: Boolean, dismiss: () -> Unit, copyId: () -> Unit) {
    val conn = model.conn
    val p = paint
    // Its usage by account, asked for each time the sheet opens (phase item 21).
    LaunchedEffect(s.nodeId, s.id) { model.loadUsageByAccount(s.nodeId, s.id) }
    var account by remember { mutableStateOf(false) }
    var labels by remember { mutableStateOf(false) }
    val days = remember { DateTimeFormatter.ofPattern("d MMM yyyy, HH:mm") }
    fun at(ms: Long) = days.format(Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()))
    Sheet(dismiss) {
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Lines(foot = 13.dp, hang = true) {
                Line(Modifier.step(34.dp), sign = { SignMark(if (model.pendingFor(s).isNotEmpty()) Sign.NeedsYou else if (!ended && sessionWorking(s)) Sign.Works else Sign.Ready) }) { Words(s.title(), strong = true, lines = 3) }
                Line(Modifier.step(20.dp)) { Words(if (ended) "it has ended" else if (s.busy) "it works" else "it is ready", color = p.textDim) }
            }
            Row(Modifier.padding(start = Guide.Margin, top = 8.dp, bottom = 12.dp)) {
                Seal(node, 72.dp, off = ended)
                Lines(Modifier.weight(1f)) {
                    Line(Modifier.step(20.dp)) { Words(node, strong = true) }
                    Line(Modifier.step(20.dp)) { Words(s.where(), color = p.textSoft) }
                    Line(Modifier.step(20.dp)) { Words(shortPath(s.cwd), color = p.textDim, lines = 3) }
                }
            }
            Told("reached", listOfNotNull(conn.node(s.nodeId)?.tailnet?.let(::netLabel), s.profile.ifEmpty { null }?.let { "profile $it" }).joinToString(", "))
            Told("begun", at(s.startedMs) + ", " + when {
                s.spawned -> "from the app or another client"
                s.wrapped -> "in a terminal, under saarthi run"
                else -> "in a terminal"
            })
            s.launchedBy.takeIf { it.isNotEmpty() && !it.startsWith("node:") }?.let { by ->
                Row {
                    Box(Modifier.weight(1f)) { Told("by", if (by.startsWith("session:")) (conn.starterOf(s)?.title() ?: s.launcherTitle).ifEmpty { "another session" } else launcherLabel(by, conn.you)) }
                    if (by.startsWith("client:")) Seal(by.removePrefix("client:"), 18.dp, Modifier.padding(end = Guide.Right, top = 5.dp), kind = SealKind.Client)
                }
            }
            s.endedMs?.let { Told("ended", at(it)) }
            Told("goes on from", s.parentId)
            Told("id", s.id, change = copyId)
            Headline(Pane.RunsWith, Modifier.padding(top = 31.dp, bottom = 10.dp))
            // Moved to another of the hub's accounts (ADR-0086): a running session under one from its next
            // request, an ended one from its next resume.
            if (harnessWord(s.harness) != "claude") Told("agent", harnessWord(s.harness))
            if (conn.claudeTokens.any { runsUnder(it, s.harness) } && conn.node(s.nodeId)?.harnesses?.firstOrNull { it.name == s.harness }?.ownLogin != true && (ended || s.claudeToken.isNotEmpty())) Pick("account", "account", s.claudeToken.ifEmpty { "own login" }, seal = s.claudeToken.ifEmpty { null }, kind = SealKind.Account) { account = true }
            else Told("account", s.claudeToken.ifEmpty { "the machine's own login" })
            model.modelOf(s)?.let { m -> Told("model", listOf(m.label.lowercase(), effortLabel(m.effort).lowercase()).filter { it.isNotEmpty() }.joinToString(", ")) }
            // An app's, a rule's for its folder, or set here (ADR-0088).
            Told("labels", s.labels.toSortedMap().entries.joinToString(", ") { "${it.key}=${it.value}" }.ifEmpty { "none, add one" }, change = { labels = true })
            Headline(Pane.Usage, Modifier.padding(top = 31.dp, bottom = 10.dp))
            model.contextOf(s)?.takeIf { it.maxTokens > 0uL }?.let { Told("context", "${(it.usedTokens.toDouble() * 100 / it.maxTokens.toDouble()).roundToInt()}% full, ${thousands(it.usedTokens)} of ${thousands(it.maxTokens)}") }
            // By the accounts that served it (phase item 21): a switch midway shows as two.
            for (g in model.usageByAccount["${s.nodeId}/${s.id}"].orEmpty()) Told(g.key.ifEmpty { "own login" }, "${thousands(g.output)} written, ${thousands(g.input + g.cacheRead + g.cacheWrite)} read, ${g.messages} messages")
            // A `<synthetic>` entry (Claude Code's own error notices) used nothing.
            val usage = v.usage.filterNot { it.model.startsWith("<") }
            if (usage.isEmpty()) Told("tokens", "none counted yet")
            for (u in usage) Told(
                modelName(u.model).lowercase(),
                "${thousands(u.outputTokens)} written, ${thousands(u.inputTokens + u.cacheWriteTokens)} read, ${thousands(u.cacheReadTokens)} from the cache" + if (u.costUsd > 0.0) ", ${dollars(u.costUsd)}" else "",
            )
            val cost = usage.sumOf { it.costUsd }
            if (usage.size > 1 && cost > 0.0) Told("in all", dollars(cost))
            Lines(foot = 9.dp) { Line(Modifier.step(25.dp)) { Words("Its agents are counted in; the cost is worked out from list prices.", color = p.textDim, lines = 3) } }
            Part("on the hub")
            val about = model.about
            if (about == null) Told("kept", "one moment") else {
                Told("kept", "${thousands(about.events)} events, ${bytes(about.bytes)}, ${thousands(about.transcriptLines)} lines")
                if (about.firstMs > 0) Told("from", listOf(at(about.firstMs), at(about.lastMs)).distinct().joinToString(" to "))
            }
            Spacer(Modifier.height(24.dp))
        }
    }
    if (account) ChoiceSheet(
        Pane.Accounts, if (ended) "resume it under" else "go on under", conn.claudeTokens.filter { runsUnder(it, s.harness) }.map { Triple(it.name, it.name, if (it.name == s.claudeToken || ended) "" else "From its next request. It writes the conversation to its cache once.") }, s.claudeToken, { account = false },
    ) { model.switchAccount(s, it) }
    if (labels) {
        var text by remember { mutableStateOf(TextFieldValue("")) }
        Sheet({ labels = false }) {
            Column(Modifier.imePadding()) {
                Lines(foot = 7.dp) { Line(Modifier.step(34.dp)) { Words("labels", strong = true) } }
                for ((k, l) in s.labels.toSortedMap()) Lines(foot = 13.dp) {
                    ButtonLine(Modifier.step(23.dp), sign = null, buttons = { GlyphButton("close", "Take $k off", p.textDim) { model.setLabels(s, "-$k") } }) { Words("$k=$l") }
                }
                Fill("another", text, { text = it }, "key=value", "By its project a session is found in history and counted in usage.")
                Ends("give it", enabled = '=' in text.text.trim()) { if (model.setLabels(s, text.text)) labels = false }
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
