package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.Agent
import uniffi.saarthi_core.AgentState
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Sender
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.agentWord
import uniffi.saarthi_core.agentWorks
import uniffi.saarthi_core.agentsSaid
import uniffi.saarthi_core.amount
import uniffi.saarthi_core.elapsed
import uniffi.saarthi_core.modelName

/** A session's agents (ADR-0104) to what is drawn of its talk or of one of theirs: [of] is the one whose conversation it is,
 *  empty in the session's own, and [open] goes to one. */
internal class Team(val agents: List<Agent>, private val cwd: String = "", val of: String = "", val open: (String) -> Unit = {}) {
    /** What one does, with its files as they are called from the session's folder. */
    fun doing(a: Agent): String = a.doing.replace("$cwd/", "")

    /** The one that a call started. */
    fun startedBy(call: Item): Agent? = agents.firstOrNull { it.call == call.id }

    fun named(id: String): String = agents.firstOrNull { it.id == id }?.name ?: "an agent"

    /** Whether a message went to an agent, and whose it is or whom it went to: by the agent's name in the talk, by who asked in its own. */
    fun whose(item: Item): Pair<Boolean, String> {
        val m = item.message
        return when (m?.from) {
            Sender.AGENT -> false to if (m.agent == of) (if (m.report) "its report" else "it wrote") else named(m.agent)
            Sender.PARENT -> true to if (m.agent == of) (agents.firstOrNull { it.id == of }?.parent?.takeIf { it.isNotEmpty() }?.let(::named) ?: "Claude") + " asked" else named(m.agent)
            else -> false to "another session"
        }
    }

    /** The agent a message leads to; null for one of another session, or in that agent's own conversation. */
    fun about(item: Item): String? = item.message?.agent?.takeIf { id -> id.isNotEmpty() && id != of && agents.any { it.id == id } }
}

internal val LocalTeam = compositionLocalOf { Team(emptyList()) }

/** Whether it works, as far as anybody knows. */
internal fun atWork(a: Agent) = agentWorks(a.state) && !a.silent

/** How an agent stands, in a word and its colour. One at work that was not heard of for long may be over: nobody knows, so it is neither. */
@Composable
private fun standing(a: Agent): Pair<String, Color> = when {
    atWork(a) -> agentWord(a.state) to paint.runBright
    a.state == AgentState.FAILED || a.state == AgentState.LIMIT -> agentWord(a.state) to paint.bad
    agentWorks(a.state) -> "not heard of" to paint.textSoft
    else -> agentWord(a.state) to paint.textDim
}

@Composable
private fun AgentSign(a: Agent) =
    if (atWork(a)) SignMark(Sign.Works) else GlyphSign("agent", standing(a).second)

/** Where an agent was started: what for, and how it stands now. A tap goes to its conversation. */
@Composable
internal fun AgentLine(a: Agent, gap: Dp = STEP, over: Boolean = false, under: Boolean = false) {
    val p = paint
    val team = LocalTeam.current
    val (word, color) = standing(a)
    Lines(Modifier.thread(over, under, gap, p.ruleStrong).press("Open its conversation") { team.open(a.id) }, foot = 13.dp, hang = true) {
        Line(Modifier.step(gap), sign = { AgentSign(a) }, end = { Words(word, color = color) }) { Words(found(a.name), color = if (atWork(a)) p.text else p.textSoft, lines = 2) }
        if (a.error.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(a.error.trim(), color = p.bad) }
    }
}

/** What an agent sent or was sent, or another session: from the left it came, to the right it went. Its first lines; a tap shows it whole, one
 *  on the name goes to the agent. */
@Composable
internal fun MessageLine(item: Item, gap: Dp) {
    val p = paint
    val team = LocalTeam.current
    val opened = LocalOpened.current
    var open by remember(item.id) { mutableStateOf(false) }
    val (went, who) = team.whose(item)
    val about = team.about(item)
    Lines(Modifier.press(if (open) "Fold it" else "Show it whole") { open = !open; if (open) opened() }, hang = true) {
        Line(Modifier.step(gap), sign = { GlyphSign(if (went) "to" else "back", p.textSoft) }, end = { Words(clockTime(item.timeMs), color = p.textDim) }) {
            Words(who, if (about != null) Modifier.press("Open its conversation") { team.open(about) } else Modifier, strong = true, lines = 2)
        }
        if (open) Markdown(item.text, 24.dp, p.textSoft)
        else Line(Modifier.step(20.dp)) { Words(found(plainText(item.text).replace(Regex("\\s*\n\\s*"), " ").trim()), color = p.textSoft, lines = 3) }
        item.result?.takeIf { it.error }?.let { Line(Modifier.step(20.dp)) { Words("it did not go: ${it.text.trim()}", color = p.bad, lines = 3) } }
    }
}

/** The agents at work, in a line of the prompt's pane, which stays the person's: Claude is woken when one reports. */
@Composable
internal fun TeamLine(agents: List<Agent>, open: () -> Unit) {
    val said = agentsSaid(agents).ifEmpty { return }
    val heard = agents.any(::atWork)
    Lines(Modifier.press("Show the agents", onClick = open)) {
        Line(Modifier.step(35.dp), sign = { if (heard) SignMark(Sign.Works) else GlyphSign("agent", paint.textSoft) }, end = { Glyph("down", paint.textSoft, Modifier.padding(end = Guide.Bearing).beside().rotate(180f)) }) { Words(said, color = paint.textSoft) }
    }
}

/** The time, again every second while [any] agent works. */
@Composable
private fun seconds(any: Boolean): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(any) { while (any) { now = System.currentTimeMillis(); delay(1000) } }
    return now
}

/** How long it worked, or has until now; null of one of which that is not known. */
private fun ran(a: Agent, now: Long): String? = if (agentWorks(a.state) && a.silent) null else elapsed(((if (agentWorks(a.state)) now else a.sinceMs) - a.startedMs).coerceAtLeast(0L).toULong())

private fun facts(a: Agent): String = listOf("${amount(a.tokens)} tokens", if (a.model.isEmpty()) "" else modelName(a.model).lowercase().replace(' ', '-'), a.kind).filter { it.isNotEmpty() }.joinToString(", ")

private enum class Which(val said: String) { All("all"), Working("at work"), Failed("failed") }

/** The agents of a session (docs/design, *A session's agents*): those at work first, each after whoever started it and
 *  under it; what each does or how it ended, and what it took. In a sheet, or in the pane beside the talk, where
 *  [steps] goes back to those. Of many, words at the head sift them. */
@Composable
internal fun AgentsList(agents: List<Agent>, open: (String) -> Unit, modifier: Modifier = Modifier, steps: (() -> Unit)? = null) {
    val p = paint
    val working = agents.count(::atWork)
    val failed = agents.count { it.state == AgentState.FAILED || it.state == AgentState.LIMIT }
    var which by remember { mutableStateOf(Which.All) }
    val now = seconds(working > 0)
    val depth = remember(agents) { agents.associate { a -> a.id to generateSequence(a) { x -> agents.firstOrNull { it.id == x.parent && it.id != x.id } }.take(6).count() - 1 } }
    val shown = agents.filter { a ->
        when (which) {
            Which.All -> true
            Which.Working -> atWork(a)
            Which.Failed -> a.state == AgentState.FAILED || a.state == AgentState.LIMIT
        }
    }
    Column(modifier) {
        Headline(Pane.Agents, Modifier.padding(top = 34.dp, bottom = 6.dp), note = listOfNotNull("${working.takeIf { it > 0 } ?: "none"} at work", if (enlarged || LocalNarrow.current && steps != null) null else "${amount(agents.fold(0uL) { n, a -> n + a.tokens })} tokens").joinToString(", "), end = steps?.let { { Quiet("steps", "Show the steps", Modifier.padding(start = 16.dp), onClick = it) } })
        if (agents.size > 8) Row(Modifier.padding(horizontal = Guide.Margin - Guide.Bearing), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            for ((w, n) in listOf(Which.All to agents.size, Which.Working to working, Which.Failed to failed)) if (w == Which.All || n > 0) Quiet("${w.said} $n", null, Modifier.padding(vertical = 12.dp), on = w == which) { which = w }
        }
        LazyColumn(contentPadding = PaddingValues(top = 4.dp, bottom = 16.dp), modifier = Modifier.fillMaxWidth()) {
            items(shown, key = { it.id }) { a -> AgentRow(a, if (which == Which.All) depth[a.id] ?: 0 else 0, now) { open(a.id) } }
        }
    }
}

@Composable
private fun AgentRow(a: Agent, depth: Int, now: Long, open: () -> Unit) {
    val p = paint
    val team = LocalTeam.current
    // Three deep is as far as there is room to stand in.
    val step = 20.dp
    val far = step * depth.coerceAtMost(3)
    Box(Modifier.press("Open its conversation", onClick = open).drawBehind {
        if (depth == 0) return@drawBehind
        // From whoever started it.
        val x = (Guide.Sign + far - step).toPx()
        val y = 20.dp.toPx() * grown()
        drawLine(p.ruleStrong, Offset(x, 0f), Offset(x, y), 1.dp.toPx())
        drawLine(p.ruleStrong, Offset(x, y), Offset(x + 9.dp.toPx(), y), 1.dp.toPx())
    }) {
        Lines(Modifier.padding(start = far), foot = 13.dp, hang = true) {
            Line(Modifier.step(25.dp), sign = { AgentSign(a) }, end = ran(a, now)?.let { { Words(it, color = p.textDim) } }) { Words(a.name, strong = true, color = if (atWork(a)) p.text else p.textSoft, lines = if (enlarged) 2 else 1) }
            // The first words of its report stand here too, once the hub gives them.
            val said = a.error.trim().ifEmpty { if (atWork(a)) team.doing(a) else "" }
            if (said.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(said, color = if (a.error.isEmpty()) p.textSoft else p.bad) }
            Line(Modifier.step(20.dp)) { Words((if (atWork(a) || a.error.isNotEmpty()) "" else standing(a).first + ", ") + facts(a), color = p.textDim) }
        }
    }
}

/** An agent's own conversation, as a session's is drawn, and read alone: Claude writes in it. In the pane at its foot
 *  stand how it is and the ways to the agent before it and the next. [s] is the session it works for, whose requests it
 *  leads back to unless that stands [beside] it. */
@Composable
internal fun AgentPage(model: AgentsModel, v: OpenSession, s: SessionInfo, id: String, beside: Boolean, back: () -> Unit, open: (String) -> Unit) {
    val p = paint
    val agents = v.agents
    val a = agents.firstOrNull { it.id == id }
    val av = remember(v, id) { model.openAgent(v, id) }
    DisposableEffect(av) {
        model.shown(av)
        onDispose { model.hidden(av) }
    }
    val reading = remember(av) { Reading() }
    val place = remember(av) { StepsPlace() }
    var sheet by remember(av) { mutableStateOf<ULong?>(null) }
    val works = a != null && agentWorks(a.state)
    val now = seconds(works)
    val waiting = !beside && model.pendingFor(s).isNotEmpty()
    val at = agents.indexOfFirst { it.id == id }
    val team = Team(agents, s.cwd, id, open)
    CompositionLocalProvider(LocalTeam provides team, LocalWays provides reading.ways) {
        Column(Modifier.fillMaxSize().background(p.ground)) {
            Box {
                Lines(foot = 13.dp, hang = true) {
                    Line(Modifier.step(34.dp), sign = { GlyphSign("back", p.text) }) { Words(a?.name ?: "an agent", strong = true, lines = if (enlarged || LocalNarrow.current) 2 else 1) }
                    Line(Modifier.step(20.dp)) { Words("agent of ${a?.parent?.takeIf { it.isNotEmpty() }?.let { x -> agents.firstOrNull { it.id == x }?.name } ?: s.title()}", color = p.textDim, lines = if (enlarged) 2 else 1) }
                }
                Box(Modifier.matchParentSize()) { Box(Modifier.width(64.dp).fillMaxHeight().press("Back", onClick = back).semantics { contentDescription = "Back" }) }
            }
            Box(Modifier.weight(1f)) { Conversation(model, av, s, Modifier, edit = {}, reading = reading, steps = { sheet = it }, agent = a) }
            Column(Modifier.rim(asks = waiting).navigationBarsPadding()) {
                // What needs the person comes first here too, and is answered in the session.
                if (waiting) Lines(Modifier.press("Go to the session", onClick = back), foot = 9.dp, hang = true) {
                    Line(Modifier.step(27.dp), sign = { SignMark(Sign.NeedsYou) }, end = { Glyph("next", p.attention, Modifier.padding(end = Guide.Bearing).beside()) }) { Words("the session needs you", color = p.attention, strong = true) }
                }
                if (a != null) {
                    val (word, color) = standing(a)
                    Lines(foot = 13.dp, hang = true) {
                        Line(Modifier.step(if (waiting) 24.dp else 27.dp), sign = { AgentSign(a) }, end = { reading.ways?.let { WaysThrough(it) } ?: ran(a, now)?.let { Words(it, color = p.textDim) } }) { Words(word, strong = true, color = if (color == p.textDim) p.text else color) }
                        if (a.error.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(a.error.trim(), color = p.bad, lines = 3) }
                        else if (works && a.doing.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(if (a.silent) "last: ${team.doing(a)}" else team.doing(a), color = p.textSoft) }
                        Line(Modifier.step(20.dp)) { Words("${a.steps} step${if (a.steps == 1u) "" else "s"}, ${facts(a)}", color = p.textDim, lines = 2) }
                    }
                }
                if (agents.size > 1) {
                    Hairline()
                    Row(Modifier.fillMaxWidth().height(48.dp * grown).padding(horizontal = Guide.Margin - Guide.Bearing), verticalAlignment = Alignment.CenterVertically) {
                        val before = agents.getOrNull(at - 1)
                        if (before != null) GlyphButton("next", "The agent before: ${before.name}", p.textSoft, before = 12.dp, after = Guide.Bearing, modifier = Modifier.rotate(180f)) { open(before.id) }
                        Words("${at + 1} of ${agents.size}", color = p.textDim)
                        agents.getOrNull(at + 1)?.let { next ->
                            Row(Modifier.weight(1f).fillMaxHeight().press("The next agent") { open(next.id) }, Arrangement.End, Alignment.CenterVertically) {
                                Words(next.name, Modifier.weight(1f, fill = false).padding(start = 24.dp, end = 8.dp), color = p.textSoft)
                                Glyph("next", p.textSoft)
                            }
                        }
                    }
                }
            }
        }
        sheet?.let { of -> Sheet({ sheet = null }) { StepsList(model, av, of, works, place, Modifier.fillMaxHeight(0.92f)) { sheet = null } } }
    }
}
