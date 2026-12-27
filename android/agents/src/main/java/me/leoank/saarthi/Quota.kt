package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.ClaudeTokenInfo
import uniffi.saarthi_core.QuotaInfo
import uniffi.saarthi_core.QuotaPeriod
import uniffi.saarthi_core.QuotaState
import uniffi.saarthi_core.RefusedTurn
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.TurnWait
import uniffi.saarthi_core.accountLeft
import uniffi.saarthi_core.otherAccount
import uniffi.saarthi_core.quotaAmount
import uniffi.saarthi_core.quotaLeft
import uniffi.saarthi_core.quotaLine
import uniffi.saarthi_core.quotaRaises
import uniffi.saarthi_core.quotaState
import uniffi.saarthi_core.quotaSubject
import uniffi.saarthi_core.quotaWho
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.tightestQuota

// The quotas on the hub's accounts where a session meets them (ADR-0111; docs/design, *Quotas*).

/** That a session waits for its turn at a quota, once it has for some two seconds: a wait can come and go within one. */
@Composable
internal fun waitsNow(s: SessionInfo): TurnWait? {
    val w = s.waits
    var long by remember(w?.sinceMs) { mutableStateOf(false) }
    LaunchedEffect(w?.sinceMs) {
        if (w == null) return@LaunchedEffect
        delay((2000 - (System.currentTimeMillis() - w.sinceMs)).coerceIn(0, 2000))
        long = true
    }
    return w?.takeIf { long }
}

/** Whose turn it is meanwhile: `demo`, or nothing where this phone does not see the quota, or it is that of all the others. */
internal fun Connection.whoWaits(w: TurnWait): String? = quotas.firstOrNull { it.id == w.quota }?.takeIf { it.label.isEmpty() || it.value != null }?.let(::quotaWho)

/** Keeps the quotas as they stand while a session is shown that is under one of its account's. */
@Composable
internal fun KeepQuotas(conn: Connection, s: SessionInfo) = LaunchedEffect(s.id, s.busy, s.waits != null, s.refused?.endedMs) {
    if (s.claudeToken.isEmpty()) return@LaunchedEffect
    do {
        conn.loadQuotas()
        delay(30_000)
    } while (s.busy)
}

/** The account that a session was refused, as it is shared with this person no more or gone (ADR-0113), while it is not there. */
internal fun Connection.lost(s: SessionInfo): String? =
    s.refused?.takeIf { r -> r.quota.isEmpty() && r.account == s.claudeToken && claudeTokens.none { it.name == r.account } }?.account

/** A session's tightest quota in its head, from four fifths on. */
@Composable
internal fun QuotaHead(q: QuotaInfo) {
    val p = paint
    val line = quotaLine(q)
    val color = if (quotaState(q) == QuotaState.SPENT) p.bad else p.attention
    Line(Modifier.step(24.dp), sign = { GlyphSign("quota", color) }) {
        Words(buildAnnotatedString { withStyle(SpanStyle(fontWeight = Type.Strong.fontWeight)) { append(shownName(line.who)) }; append(" " + line.says) }, color = color, lines = 2)
    }
}

/** Under a refused turn: how it can go on. [prompt] is what it was asked, null where nobody's prompt began it. */
@Composable
internal fun GoOn(model: AgentsModel, s: SessionInfo, at: RefusedTurn, prompt: String?) {
    val conn = model.conn
    val view = LocalView.current
    val q = conn.quotas.firstOrNull { it.id == at.quota }
    var raising by remember { mutableStateOf(false) }
    val other = remember(conn.claudeTokens.toList(), conn.quotas.toList(), s) { otherAccount(conn.claudeTokens, conn.quotas, s.claudeToken, s.labels, s.launchedBy) }
    val said = prompt?.replace('\n', ' ')?.let { if (enlarged) "" else "“" + (if (it.length > 18) it.take(17) + "…" else it) + "”" }
    Column(Modifier.padding(top = 12.dp)) {
        if (q != null && q.canSet) Act("raise it", "now ${quotaAmount(q, q.most)}", icon = "prompt") { raising = true }
        // Refused the account itself: the same again is refused again, until it is there for this person once more.
        val gone = conn.lost(s) != null
        if (prompt != null && !gone) Act("send it again", said.orEmpty(), icon = "prompt") { view.tick(); model.sendAgain(s, prompt) }
        if (prompt != null && other != null) Act("go on under ${other.name}", accountLeft(other).ifEmpty { if (enlarged) "" else "and send it again" }, icon = "prompt") { view.tick(); model.sendAgain(s, prompt, account = other.name) }
        if (gone && other == null) Lines(hang = true) { Line(Modifier.step(20.dp)) { Words("There is no other account to go on under.", color = paint.textSoft, lines = 2) } }
    }
    if (raising && q != null) RaiseSheet(conn, q, dismiss = { raising = false }, again = prompt?.let { words -> { most, done -> model.sendAgain(s, words, most = most, done = done) } })
}

/** Under the account that a new session is begun with: how much of it is left for it; once that is nothing, how it can begin
 *  after all. */
@Composable
internal fun QuotaOfNew(conn: Connection, q: QuotaInfo, other: ClaudeTokenInfo?, use: (String) -> Unit) {
    val p = paint
    var raising by remember { mutableStateOf(false) }
    if (quotaState(q) != QuotaState.SPENT) {
        Lines(hang = true, foot = 13.dp) { Line(Modifier.step(16.dp)) { Words(shownName(quotaLeft(q)), color = if (quotaState(q) == QuotaState.QUIET) p.textDim else p.attention, lines = 2) } }
        return
    }
    Lines(hang = true, foot = 11.dp) {
        Line(Modifier.step(20.dp), sign = { SignMark(Sign.Failed) }) { Words(shownName(spentWords(q)), lines = 4) }
    }
    if (other != null) Act("use ${other.name}", accountLeft(other), icon = "prompt") { use(other.name) }
    if (q.canSet) Act("raise it", "now ${quotaAmount(q, q.most)}", icon = "prompt") { raising = true }
    if (raising) RaiseSheet(conn, q, dismiss = { raising = false }, again = null)
}

/** `demo has used its 30% of work. It starts anew on Mon 05:30.` */
private fun spentWords(q: QuotaInfo): String = quotaLine(q).let { "${it.who} ${it.says}." } +
    (if (q.untilMs > 0) " It starts anew ${whenAnew(q)}." else "") + if (q.canSet) "" else " An admin can raise it."

private fun whenAnew(q: QuotaInfo): String = whenLabel(q.untilMs).let { if (' ' in it) "on $it" else "at $it" }

/** Raises a quota, and with [again] sends the refused prompt once that is done, in one touch. It closes when the hub has
 *  taken it, and stays with what was chosen when it did not. */
@Composable
internal fun RaiseSheet(conn: Connection, q: QuotaInfo, dismiss: () -> Unit, again: ((Double, (Boolean) -> Unit) -> Unit)?) = Sheet(dismiss) {
    val p = paint
    // As it was when this was opened: what is chosen does not move under a finger.
    val was = remember { q }
    val choices = remember { quotaRaises(was) }
    var most by remember { mutableStateOf(choices.getOrNull(1) ?: choices.last()) }
    var works by remember { mutableStateOf(false) }
    val done = { through: Boolean -> works = false; if (through) dismiss() }
    val window = was.period == QuotaPeriod.FIVE_HOURS || was.period == QuotaPeriod.SEVEN_DAYS
    val account = conn.claudeTokens.firstOrNull { it.name == was.account }
    val ofAccount = if (was.period == QuotaPeriod.FIVE_HOURS) account?.fiveHourPct else account?.sevenDayPct
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Lines(foot = 11.dp) { Line(Modifier.step(34.dp), sign = { GlyphSign("down", p.text) }) { Words("raise the quota of ${shownName(quotaSubject(was))}", strong = true, lines = 2) } }
        Lines(foot = 12.dp) {
            Line(Modifier.step(22.dp), end = { if (was.untilMs > 0) Words("anew ${whenLabel(was.untilMs)}", color = p.textDim) }) {
                Words(when (was.period) { QuotaPeriod.FIVE_HOURS -> "5 hours"; QuotaPeriod.SEVEN_DAYS, QuotaPeriod.WEEK -> "this week"; QuotaPeriod.DAY -> "today"; QuotaPeriod.MONTH -> "this month" }, color = p.textDim)
            }
        }
        // All of the window, or of tokens the most that is offered.
        val all = if (window) 100.0 else choices.last()
        Box(Modifier.fillMaxWidth().padding(horizontal = Guide.Margin).height(16.dp).clearAndSetSemantics {}.drawBehind {
            fun at(n: Double) = (n / all).coerceIn(0.0, 1.0).toFloat() * size.width
            val (top, foot) = 3.dp.toPx() to 13.dp.toPx()
            drawRect(p.surface, Offset(0f, top), Size(size.width, foot - top))
            drawRect(p.textSoft, Offset(0f, top), Size(at(most), foot - top))
            drawRect(p.bad, Offset(0f, top), Size(at(was.used), foot - top))
            drawRect(p.rule, Offset(0f, foot), Size(size.width, 1.dp.toPx()))
            val mark = 2.dp.toPx()
            drawRect(p.text, Offset((at(most) - mark).coerceAtLeast(0f), 0f), Size(mark, size.height))
        })
        Lines(foot = 16.dp) {
            Line(Modifier.step(22.dp), end = { if (window && ofAccount != null && !enlarged) Words("${ofAccount.toInt()}% of ${was.account} is used", color = p.textSoft) }) { Words("${quotaAmount(was, was.used)} used", color = p.bad) }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = Guide.Margin), verticalAlignment = Alignment.CenterVertically) {
            if (!enlarged) Words("up to", Modifier.weight(1f), color = p.textDim)
            for (n in choices) {
                val on = n == most
                // The crimson line under the one that is chosen, as wide as its words.
                Box(Modifier.weight(1f).height(48.dp).semantics { selected = on }.press("Raise it to this", enabled = !works) { most = n }, Alignment.Center) {
                    Words(quotaAmount(was, n), Modifier.drawBehind { if (on) drawRect(p.place, Offset(0f, size.height + 4.dp.toPx()), Size(size.width, 2.dp.toPx())) }, color = if (on) p.text else p.textSoft, strong = on)
                }
            }
        }
        if (again != null) Ends("raise it", if (enlarged) "and send" else "and send the prompt again", works = works, enabled = !works) { works = true; again(most, done) }
        else Ends("raise it", "to ${quotaAmount(was, most)}", works = works, enabled = !works) { works = true; conn.raiseQuota(was, most, done) }
        if (again != null) Act("only raise it", icon = "prompt", enabled = !works) { works = true; conn.raiseQuota(was, most, done) }
        Box(Modifier.height(12.dp))
    }
}
