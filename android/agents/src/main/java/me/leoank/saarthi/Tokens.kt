package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import kotlin.math.roundToInt
import uniffi.saarthi_core.ClaudeTokenInfo
import uniffi.saarthi_core.OwnPart
import uniffi.saarthi_core.QuotaState
import uniffi.saarthi_core.Sharing
import uniffi.saarthi_core.accountSharing
import uniffi.saarthi_core.ago

/** Within this many days of expiring, a token is shown as due (the hub reminds then too). */
private const val DUE_DAYS = 30L

private val date: DateTimeFormatter = DateTimeFormatter.ofPattern("d MMM yyyy")

/** The Claude accounts the hub holds as named `claude setup-token` tokens (ADR-0039): how much of each one's
 *  windows is used as a session under it last reported (ADR-0042), when its token ends, which machines
 *  start sessions under it, and the model they start on when none is picked (ADR-0079). */
@Composable
fun TokensScreen(model: Connection, snackbar: SnackbarHostState, back: () -> Unit) {
    LaunchedEffect(Unit) { model.loadAccounts() }
    LaunchedEffect(model.claudeTokens.size) { model.loadModels() }
    var ends by remember { mutableStateOf<ClaudeTokenInfo?>(null) }
    var starts by remember { mutableStateOf<ClaudeTokenInfo?>(null) }
    val p = paint
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            PageHead("accounts", Pane.Accounts, back)
            LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 24.dp)) {
                if (model.claudeTokens.isEmpty()) item { Lines { Line(Modifier.step(31.dp)) { Words("None yet. The hub holds them, from its page or its --claude-tokens file.", color = p.textDim, lines = 3) } } }
                itemsIndexed(model.claudeTokens, key = { _, t -> t.name }) { i, t ->
                    if (i > 0) Hairline(Modifier.padding(top = 12.dp))
                    Account(t, model.nodes.filter { it.defaultClaudeToken == t.name }.map { it.name }, model.modelChoices(t.name).firstOrNull { it.value == t.defaultModel && it.value.isNotEmpty() }?.label ?: t.defaultModel, accountSharing(t, model.claudeTokens, model.quotas, model.weeks), ends = { ends = t }) { starts = t }
                }
            }
        }
        Notices(snackbar, Modifier.align(Alignment.BottomCenter))
    }
    starts?.let { t ->
        ChoiceSheet(Pane.Model, "a session starts on", model.modelChoices(t.name).map { Triple(it.value, if (it.value.isEmpty()) "Claude's own choice" else it.label, it.detail) }, t.defaultModel, { starts = null }) { model.setClaudeTokenModel(t.name, it) }
    }
    ends?.let { t ->
        var day by remember { mutableStateOf(Instant.ofEpochMilli(t.expiresMs).atZone(ZoneOffset.UTC).toLocalDate().toString().let { TextFieldValue(it, TextRange(it.length)) }) }
        val read = runCatching { LocalDate.parse(day.text.trim()) }.getOrNull()
        Sheet({ ends = null }) {
            Column(Modifier.imePadding()) {
                Headline(Pane.Accounts, Modifier.padding(top = 34.dp), english = "${t.name}'s token ends")
                Fill("on", day, { day = it }, "2027-12-25", "Year, month, day. A token is good for a year; unless a day is written here, that is counted from when the hub first read it.", keys = KeyboardType.Number)
                if (t.expirySet) Acts(Modifier.padding(bottom = 8.dp)) { Ask("count a year again") { model.setClaudeTokenExpiry(t.name, 0); ends = null } }
                Ends("save it", read?.format(date).orEmpty(), enabled = read != null) {
                    model.setClaudeTokenExpiry(t.name, read!!.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli())
                    ends = null
                }
            }
        }
    }
}

/** One account: its seal and name, its two windows, and what of it can be changed. */
@Composable
private fun Account(t: ClaudeTokenInfo, on: List<String>, starts: String, shared: Sharing, ends: () -> Unit, pick: () -> Unit) {
    val now = System.currentTimeMillis()
    val days = (t.expiresMs - now) / 86_400_000
    /** How much of a window is used and when it begins anew, as Claude's answers say. */
    fun window(pct: Double?, resets: Long?): String {
        if (pct == null) return ""
        val m = ((resets ?: 0) * 1000 - now + 59_999) / 60_000
        val rest = when {
            m <= 0 -> ""
            m < 60 -> ", anew in ${m}m"
            m < 1440 -> ", anew in ${m / 60}h ${"%02d".format(m % 60)}m"
            else -> ", anew in ${m / 1440}d ${(m % 1440) / 60}h"
        }
        return "${pct.roundToInt()}%$rest"
    }
    Box {
        Lines(foot = 11.dp) {
            Line(Modifier.step(32.dp), broad = true, end = if (shared.whose.isEmpty()) null else ({ Words(shared.whose, color = paint.textSoft) })) { Words(t.name, strong = true) }
            if (shared.with.isNotEmpty()) Line(Modifier.step(20.dp), broad = true) { Words(shared.with, color = paint.textSoft, lines = 3) }
            Line(Modifier.step(20.dp), broad = true) { Words(if (on.isEmpty()) "no machine starts under it" else "where ${on.joinToString(", ")} starts", color = paint.textDim, lines = 2) }
        }
        Seal(t.name, 40.dp, Modifier.padding(start = Guide.Broad - 20.dp, top = 15.dp), kind = SealKind.Account)
    }
    if (t.usageMs > 0) {
        Told("5 hours", window(t.fiveHourPct, t.fiveHourResetsS))
        Told("7 days", window(t.sevenDayPct, t.sevenDayResetsS))
        shared.part?.let { Part(it) }
        if (shared.rest.isNotEmpty()) Lines(foot = 9.dp) { Line(Modifier.step(20.dp)) { Words(shared.rest, color = paint.textSoft, lines = 2) } }
        Told("seen", ago(t.usageMs, System.currentTimeMillis()))
    } else Told("used", "not seen yet: it shows once a session ran under it")
    for (person in shared.people) Lines(foot = 3.dp) { Line(Modifier.step(20.dp)) { Words(person, color = paint.textSoft, lines = 2) } }
    Told("ends", "${date.format(Instant.ofEpochMilli(t.expiresMs).atZone(ZoneOffset.UTC))}, " + when {
        t.expiresMs <= now -> "it has ended"
        days == 0L -> "today"
        else -> "in $days days"
    }, bad = days < DUE_DAYS, change = ends.takeIf { t.canSet })
    Told("starts on", starts.lowercase().ifEmpty { "Claude's own choice" }, change = pick.takeIf { t.canSet })
}

/** What somebody has of another's account (ADR-0113): a bar that is full at their limit, however full the account is. */
@Composable
private fun Part(of: OwnPart) {
    val p = paint
    Told("yours", of.numbers)
    val ink = when (of.state) {
        QuotaState.QUIET -> p.run
        QuotaState.NEARLY, QuotaState.SPENT_WARNS -> p.attention
        QuotaState.SPENT -> p.bad
    }
    Box(Modifier.fillMaxWidth().padding(start = Guide.Margin, end = Guide.Right, top = 2.dp, bottom = 8.dp).height(14.dp).clearAndSetSemantics {}.drawBehind {
        val (top, foot) = 5.dp.toPx() to 13.dp.toPx()
        drawRect(ink, Offset(0f, top), Size((of.full * size.width).toFloat(), foot - top))
        drawRect(p.textSoft, Offset(0f, foot), Size(size.width, 1.dp.toPx()))
        val mark = 2.dp.toPx()
        drawRect(p.text, Offset(size.width - mark, 0f), Size(mark, size.height))
    })
}
