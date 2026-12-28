package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Listed
import uniffi.saarthi_core.ListedKind
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.Sift
import uniffi.saarthi_core.Step
import uniffi.saarthi_core.StepCount
import uniffi.saarthi_core.ToolKind
import uniffi.saarthi_core.ToolResult
import uniffi.saarthi_core.isEditTool

/** What a session's conversation shows now, for what stands beside it and the ways through it. */
internal class Reading {
    /** The turn at the foot of what is seen, by its start. */
    var turn by mutableStateOf<ULong?>(null)
    /** The ways through it, while the person is away from its end. */
    var ways by mutableStateOf<Ways?>(null)
}

/** "20 steps, 8 edits, 4 failed": what failed in pink, and with [strong] the number of steps bright. */
@Composable
internal fun stepsSaid(c: StepCount, strong: Boolean = false): AnnotatedString {
    val p = paint
    fun many(n: UInt, one: String) = "$n $one" + if (n == 1u) "" else "s"
    return buildAnnotatedString {
        if (strong) withStyle(SpanStyle(color = p.text, fontWeight = FontWeight.SemiBold)) { append(many(c.steps, "step")) } else append(many(c.steps, "step"))
        if (c.edits > 0u) append(", " + many(c.edits, "edit"))
        if (c.failed > 0u) withStyle(SpanStyle(color = p.bad)) { append(", ${c.failed} failed") }
    }
}

/** The line a stretch of steps folds under, between one thing Claude said and the next. The only one of
 *  its turn has the turn's own number, which the line over the turn says. */
@Composable
internal fun Stretch(count: StepCount, only: Boolean, open: Boolean, gap: Dp, toggle: () -> Unit) =
    Box(Modifier.thread(over = false, under = open, gap, paint.ruleStrong)) {
        Fold(open, if (open) "Fold these steps" else "Show these steps", gap, toggle) { if (only) Words("the steps", color = paint.textDim) else Words(stepsSaid(count), color = paint.textDim) }
    }

/** A step, on the line that goes down its stretch: the sign of what kind it is, what it touched, bright
 *  where it changed something and dim where it only looked, and what came of it. Why it failed stands
 *  under it. A tap opens it alone: its change, or what was asked and what came back hangs from its place
 *  on the line. [over] and [under]: the line comes from a step before, and goes on to another. */
@Composable
internal fun StepLine(call: Item, cwd: String, open: Boolean, gap: Dp = STEP, over: Boolean = false, under: Boolean = false, where: String? = null, toggle: () -> Unit) {
    val p = paint
    val result = call.result
    val edits = isEditTool(call.kind)
    // A path under the session's directory reads better without it.
    val headline = call.text.removePrefix(cwd.trimEnd('/') + "/")
    val changed = result?.diff ?: call.detail?.takeIf { edits }
    val files = remember(changed) { changed?.let { filesOf(it, cwd) }.orEmpty() }
    val failed = result?.error == true
    val looks = call.kind == ToolKind.READ || call.kind == ToolKind.SEARCH || call.kind == ToolKind.FETCH
    val ink = if (edits) p.text else if (looks) p.textDim else p.textSoft
    Lines(
        Modifier.thread(over, under, gap, p.ruleStrong).press(if (open) "Fold it" else "Open it", enabled = result != null || call.detail != null, onClick = toggle),
        foot = if (open) 20.dp else 13.dp, hang = true,
    ) {
        Line(
            Modifier.step(gap),
            sign = { GlyphSign(signOf(call.kind), if (failed) p.bad else ink) },
            end = when {
                failed -> ({ Words("failed", color = p.bad) })
                files.any { it.added + it.removed > 0 } -> ({ Count(files.sumOf { it.added }, files.sumOf { it.removed }) })
                result != null -> ({ outcome(result, call.kind).let { (few, color) -> Words(few, Modifier.widthIn(max = 134.dp), color = color) } })
                else -> null
            },
        ) { Words(found(if (call.kind == ToolKind.OTHER || call.kind == ToolKind.TODO || call.kind == ToolKind.AGENT) AnnotatedString(said(call, headline)) else codeOf(headline, if (call.kind == ToolKind.SHELL) COMMAND else "")), color = ink, lines = if (open) MANY else 1) }
        // The line of it that has what is searched for.
        if (where != null) Line(Modifier.step(20.dp)) { Words(found(where), color = p.textDim) }
        if (failed) Line(Modifier.step(20.dp)) { Words(found(whyFailed(result!!)), color = p.bad, lines = if (open) MANY else 1) }
        if (open) CompositionLocalProvider(LocalGround provides (Guide.Text - 8.dp to 0.dp)) { StepOpened(call, headline, files) }
    }
}

/** The sign of what kind of thing a tool does. */
private fun signOf(kind: ToolKind): String = when (kind) {
    ToolKind.SHELL -> "shell"
    ToolKind.READ -> "read"
    ToolKind.EDIT -> "edit"
    ToolKind.WRITE -> "write"
    ToolKind.SEARCH -> "find"
    ToolKind.FETCH -> "web"
    ToolKind.AGENT -> "agent"
    ToolKind.TODO -> "todo"
    ToolKind.ASK -> "question"
    ToolKind.OTHER -> "tool"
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

/** From the foot of the step before to a step's baseline: 38 from one to the next. */
internal val STEP = 25.dp

/** The first line that says something: Claude Code puts a command's exit code before it. */
private fun whyFailed(result: ToolResult): String {
    val lines = result.text.trim().lines().filter { it.isNotBlank() }
    return (lines.firstOrNull { !it.startsWith("Exit code ") } ?: lines.firstOrNull() ?: "it said nothing").trim()
}

/** A question Claude put to the person, and the answer: it is talk, and never folds away. */
@Composable
internal fun AskedLine(call: Item, gap: Dp) = Lines {
    Line(Modifier.step(gap)) { Words(found("asked: ${call.text}"), color = paint.textSoft, lines = MANY) }
    call.result?.let { result -> Line(Modifier.step(20.dp)) { Words(found(result.text.trim()), color = if (result.error) paint.bad else paint.text, lines = 6) } }
}

/** The line over a turn, the talk's own (docs/design, *A session*): how many steps it took and how many
 *  failed, and a tap opens them. It stays at the head of the talk while its turn is read, and the next
 *  one's pushes it out. A turn without steps to speak of has its [time] there, and one that began on an older page only [part] of its steps. Once its prompt has left at the top the prompt's [words] are on it, and a tap on
 *  those goes back to it. Always as high, so that nothing moves while a turn runs. */
@Composable
internal fun TurnLine(count: StepCount, part: Boolean, words: String?, time: String, back: () -> Unit, open: (() -> Unit)?) {
    val p = paint
    // A single step stands in the talk itself.
    val some = count.steps > 1u
    Box(Modifier.background(p.ground).fillMaxWidth().height(TURN * grown)) {
        Box(Modifier.matchParentSize().press("Show this turn's steps", enabled = some && open != null) { open?.invoke() })
        Lines(hang = words != null) {
            Line(
                Modifier.step(25.dp),
                sign = words?.let { { GlyphSign("prompt", p.textDim) } },
                end = if (!some) null else ({
                    Row {
                        if (words != null) Words(if (LocalNarrow.current) stepsShort(count) else stepsSaid(count), Modifier.alignByBaseline(), color = p.textSoft)
                        if (open != null) Glyph("down", p.textSoft, Modifier.padding(start = 12.dp, end = Guide.Bearing).beside().alignByBaseline().rotate(180f))
                    }
                }),
            ) {
                if (words != null) Words(words.replace('\n', ' '), Modifier.press("Go to this prompt", onClick = back), color = p.textDim)
                else if (some) Words(if (part) AnnotatedString("the last ") + stepsSaid(count) else stepsSaid(count), color = p.textSoft)
                else Words(time, color = p.textDim)
            }
        }
        Hairline(Modifier.align(Alignment.BottomCenter))
    }
}

/** How high it is. */
internal val TURN = 40.dp

/** "43 steps ×5", where there is little room. */
@Composable
private fun stepsShort(c: StepCount): AnnotatedString = buildAnnotatedString {
    append("${c.steps} step" + if (c.steps == 1u) "" else "s")
    if (c.failed > 0u) withStyle(SpanStyle(color = paint.bad)) { append(" ×${c.failed}") }
}

/** What like steps were about, each once: `queue.rs ×2, job.rs`. */
private fun about(steps: List<Item>): String {
    val names = steps.map { (it.text.lineSequence().firstOrNull() ?: "").trim().let { t ->
        when (it.kind) {
            ToolKind.READ, ToolKind.EDIT, ToolKind.WRITE -> t.trimEnd('/').substringAfterLast('/')
            // The program and what it was told to do.
            ToolKind.SHELL -> t.split(' ').let { w -> w.take(if (w.size > 1 && !w[1].startsWith("-")) 2 else 1) }.joinToString(" ")
            else -> t
        }
    } }
    return names.distinct().joinToString(", ") { n -> names.count { it == n }.let { if (it > 1) "$n ×$it" else n } }
}

/** Steps of one kind that follow each other, as one: their sign, what they were about, and what came of them
 *  together. A tap opens it to them. */
@Composable
internal fun LikeLine(steps: List<Item>, cwd: String, open: Boolean, gap: Dp = STEP, over: Boolean = false, under: Boolean = false, toggle: () -> Unit) {
    val p = paint
    val first = steps.firstOrNull() ?: return
    val kind = first.kind.let { if (it == ToolKind.WRITE) ToolKind.EDIT else it }
    val n = steps.size
    val ink = when (kind) {
        ToolKind.EDIT -> p.text
        ToolKind.READ, ToolKind.SEARCH, ToolKind.FETCH -> p.textDim
        else -> p.textSoft
    }
    val files = remember(steps) { if (kind == ToolKind.EDIT) steps.flatMap { s -> (s.result?.diff ?: s.detail)?.let { filesOf(it, cwd) }.orEmpty() } else emptyList() }
    val words = remember(steps) { if (kind == ToolKind.OTHER || kind == ToolKind.TODO) said(first, "") else about(steps) }
    Lines(Modifier.thread(over, under, gap, p.ruleStrong).press(if (open) "Fold these $n steps" else "Show these $n steps", onClick = toggle), foot = 13.dp, hang = true) {
        Line(
            Modifier.step(gap),
            sign = { GlyphSign(if (open) "down" else signOf(kind), if (open) p.textDim else ink) },
            end = {
                if (kind == ToolKind.EDIT && files.any { it.added + it.removed > 0 }) Count(files.sumOf { it.added }, files.sumOf { it.removed })
                else Words(when (kind) {
                    ToolKind.READ, ToolKind.EDIT -> "$n files"
                    ToolKind.SHELL -> "$n commands"
                    ToolKind.SEARCH -> "$n searches"
                    ToolKind.FETCH -> "$n pages"
                    else -> "×$n"
                }, color = p.textDim)
            },
        ) { Words(words, color = if (open) p.textDim else ink) }
    }
}

/** Where in the steps one is, kept while their sheet is closed: what is open, and which was gone to. */
internal class StepsPlace {
    /** What is open: steps, what was said and prompts, by their keys, and lines of like steps by `like` and the first one's. */
    val open = mutableStateListOf<String>()
    var gone by mutableStateOf<String?>(null)
    /** The stretch that was asked for, by its first step or what comes before it. */
    var asked by mutableStateOf<ULong?>(null)
}

/** The whole conversation as its steps, turn by turn, each in a line and like ones in one, with what was said between
 *  them, which opens too: in a sheet over the talk, or in a pane beside it. It begins at the turn [at], and what is
 *  older comes in as one goes up. Words at its head sift the steps, a line searches them, and two words at its foot go
 *  from failure to failure. */
@Composable
internal fun StepsList(model: AgentsModel, v: OpenSession, at: ULong, running: Boolean, place: StepsPlace, modifier: Modifier = Modifier, /** To the list of agents, where that stands in the same place. */ team: (() -> Unit)? = null, close: (() -> Unit)? = null) {
    val p = paint
    val scope = rememberCoroutineScope()
    val list = remember(v) { LazyListState() }
    var sift by remember(v) { mutableStateOf(Sift.ALL) }
    var field by remember(v) { mutableStateOf(TextFieldValue("")) }
    val query = field.text.trim().takeIf { it.length >= 2 }.orEmpty()
    // Worked out beside the screen's own thread: a long talk has thousands.
    var shown by remember(v) { mutableStateOf<List<Listed>?>(null) }
    var count by remember(v) { mutableStateOf(StepCount(0u, 0u, 0u, 0u)) }
    var asked by remember(v) { mutableStateOf("") }
    LaunchedEffect(v.version, sift, query) {
        if (query.isNotEmpty()) delay(150)
        val (l, c) = withContext(Dispatchers.Default) { v.view.listed(sift, query) to v.view.countAll() }
        shown = l
        count = c
        // What was found last is seen first.
        if (query != asked && query.isNotEmpty() && l.isNotEmpty()) list.scrollToItem(l.size)
        asked = query
    }
    val rows = shown.orEmpty()
    val all by remember(v) { derivedStateOf { items(shown.orEmpty(), place) } }
    // While it runs the list keeps to its end, as the conversation does, until the person goes up.
    var stick by remember(v) { mutableStateOf(running && at == v.view.rows(v.rows.toUInt() - 1u, 1u).lastOrNull()?.turnStart) }
    var dragged by remember(v) { mutableStateOf(false) }
    LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) dragged = true } }
    LaunchedEffect(list.isScrollInProgress) {
        if (!list.isScrollInProgress && dragged) {
            dragged = false
            stick = !list.canScrollForward
        }
    }
    LaunchedEffect(rows.lastOrNull()?.key, rows.size) { if (stick && rows.isNotEmpty()) list.scrollToItem(all.lastIndex) }
    // To the turn that is asked for, and beside the talk to the one that is read there.
    var begun by remember(v) { mutableStateOf(false) }
    LaunchedEffect(at, shown != null) {
        if (rows.isEmpty()) return@LaunchedEffect
        val to = all.indexOfFirst { it is Entrance.Head && it.of.turn == at }
        if (to >= 0 && !stick) if (begun) list.animateScrollToItem(to) else list.scrollToItem(to)
        begun = true
    }
    LaunchedEffect(place.asked, rows) {
        val to = place.asked ?: return@LaunchedEffect
        val i = all.indexOfFirst { e -> e is Entrance.Of && e.of.steps.any { it.seq >= to } && e.of.kind == ListedKind.STEPS }
        place.asked = null
        if (i >= 0) { stick = false; scope.launch { list.animateScrollToItem(i) } }
    }
    // What is older: near the top, or while something is looked for.
    val nearTop by remember(list) { derivedStateOf { list.firstVisibleItemIndex <= 4 } }
    LaunchedEffect(nearTop, query, v.olderMore, v.olderLoading, shown != null) {
        if (shown != null && (nearTop && begun || query.isNotEmpty()) && v.olderMore && !v.olderLoading) model.loadOlder(v)
    }
    /** To the next failure from the last one gone to, while that is in sight, else from the top of what is. */
    fun fail(by: Int) {
        val fails = all.indices.filter { i -> (all[i] as? Entrance.Of)?.of?.steps?.singleOrNull()?.failed == true }
        val gone = all.indexOfFirst { e -> e is Entrance.Of && e.of.steps.singleOrNull()?.key == place.gone && place.gone != null }.takeIf { g -> list.layoutInfo.visibleItemsInfo.any { it.index == g } }
        val from = gone ?: if (by > 0) list.firstVisibleItemIndex - 1 else list.firstVisibleItemIndex
        stick = false
        // Past the first one that is here the way goes to the top, where what is older comes in.
        val to = (if (by > 0) fails.firstOrNull { it > from } else fails.lastOrNull { it < from })
            ?: run { if (by < 0 && v.olderMore) scope.launch { list.animateScrollToItem(0) }; return }
        place.gone?.let { place.open.remove(it) }
        place.gone = (all[to] as Entrance.Of).of.steps[0].key
        if (place.gone!! !in place.open) place.open.add(place.gone!!)
        // Under its turn's line, which stays at the head.
        scope.launch { list.animateScrollToItem((to - 2).coerceAtLeast(0)) }
    }
    Column(modifier.imePadding()) {
        Lines(foot = 9.dp) {
            Line(Modifier.step(34.dp), end = if (close != null) ({ GlyphButton("down", "Close the steps", p.textSoft, before = 24.dp, after = Guide.Bearing, modifier = Modifier.beside(), onClick = close) }) else if (team != null) ({ Quiet("agents ${v.agents.size}", "Show the agents", onClick = team) }) else null) {
                Row {
                    Words("steps", Modifier.alignByBaseline(), strong = true)
                    // How far back it knows of any.
                    val since = remember(v.version) { v.view.item(0u)?.timeMs }
                    Words(if (!v.olderMore) "of the whole talk" else if (v.olderLoading) "looking further back" else since?.let { "since ${whenLabel(it)}" }.orEmpty(), Modifier.padding(start = 17.dp).alignByBaseline(), color = p.textDim)
                }
            }
        }
        Lines(foot = 5.dp) {
            Line(Modifier.step(23.dp), sign = { GlyphSign("find", p.textSoft) }, end = if (field.text.isEmpty()) null else ({
                GlyphButton("close", "Clear the search", p.textSoft, after = Guide.Bearing, modifier = Modifier.beside()) { field = TextFieldValue("") }
            })) { Writing(field, { field = it.copy(text = it.text.replace("\n", "")) }, "a file, a command, a word", lines = 1, waits = false) }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Guide.Margin - Guide.Bearing), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            for ((s, n) in listOf(Sift.ALL to count.steps, Sift.EDITS to count.edits, Sift.FAILED to count.failed, Sift.AGENTS to count.agents)) {
                if (s == Sift.ALL || n > 0u) Quiet("${s.name.lowercase()} $n", null, Modifier.padding(vertical = 14.dp), on = s == sift) { sift = s }
            }
        }
        CompositionLocalProvider(LocalFind provides query) {
            LazyColumn(state = list, contentPadding = PaddingValues(bottom = 16.dp), modifier = Modifier.weight(1f).fillMaxWidth()) {
                if (shown != null && all.isEmpty()) item(key = "none") {
                    Lines(hang = true) { Line(Modifier.step(28.dp)) { Words(if (v.olderMore) "none so far" else if (query.isNotEmpty()) "nobody said or did it" else "none", color = p.textDim) } }
                }
                // Each turn's line, which stays, and then what is of it.
                val heads = all.indices.filter { all[it] is Entrance.Head }
                for ((k, h) in heads.withIndex()) {
                    val turn = all[h].of
                    stickyHeader(key = turn.key, contentType = "turn") { TurnHead(v, turn, remember(v.version, turn.turn) { v.view.countSteps(turn.turn) }, turn.key in place.open) { place.toggle(turn.key) } }
                    items((heads.getOrNull(k + 1) ?: all.size) - h - 1, key = { i -> all[h + 1 + i].key }) { n ->
                        val i = h + 1 + n
                        val e = all[i]
                        if (e is Entrance.Whole) v.view.item(e.of.item)?.let { x -> SelectionContainer { Lines(foot = 13.dp, hang = true) { Line(Modifier.step(23.dp)) { Words(found(x.text.trim()), lines = MANY) } } } }
                        else {
                            fun kind(at: Int) = (all.getOrNull(at) as? Entrance.Of)?.of?.kind
                            if (e.of.kind == ListedKind.SAID) SaidBetween(v, e.of, first = kind(i - 1) == null, open = e.key in place.open) { place.toggle(e.key) }
                            else StepRow(v, e.of.steps, place, query, over = kind(i - 1) == ListedKind.STEPS, under = kind(i + 1) == ListedKind.STEPS)
                        }
                    }
                }
            }
        }
        if (count.failed > 0u) {
            Hairline()
            Row(Modifier.fillMaxWidth().height(52.dp * grown).padding(horizontal = Guide.Margin - Guide.Bearing), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                Jump("failure before", up = true) { fail(-1) }
                Jump("next failure", up = false) { fail(1) }
            }
        }
    }
}

/** A line of the list as it is laid out: a turn's, which stays at the head, its prompt whole once that is opened, or
 *  something of it. */
private sealed class Entrance(val of: Listed, val key: String) {
    class Head(of: Listed) : Entrance(of, of.key)
    class Whole(of: Listed) : Entrance(of, "whole-${of.key}")
    class Of(of: Listed) : Entrance(of, of.key)
}

private fun items(rows: List<Listed>, place: StepsPlace): List<Entrance> = rows.flatMap { r ->
    if (r.kind != ListedKind.TURN) listOf(Entrance.Of(r))
    else if (r.key in place.open && r.said.isNotEmpty()) listOf(Entrance.Head(r), Entrance.Whole(r)) else listOf(Entrance.Head(r))
}

private fun StepsPlace.toggle(key: String) { if (!open.remove(key)) open.add(key) }

/** A turn in the list: the prompt that began it, how many steps it took and when. It stays at the head while its
 *  steps are read, and a tap shows the prompt whole. */
@Composable
private fun TurnHead(v: OpenSession, t: Listed, count: StepCount, open: Boolean, toggle: () -> Unit) {
    val p = paint
    val known = t.said.isNotEmpty()
    // Nobody typed what an agent or another session wrote.
    val message = remember(t) { v.view.item(t.item) }?.takeIf { it.role == Role.MESSAGE }?.let { LocalTeam.current.whose(it) }
    Box(Modifier.background(p.ground).fillMaxWidth().height(TURN * grown).press(if (open) "Fold the prompt" else "Show the prompt whole", enabled = known, onClick = toggle)) {
        Lines(hang = true) {
            Line(Modifier.step(25.dp), sign = { GlyphSign(if (message == null) "prompt" else if (message.first) "to" else "back", if (known) p.text else p.textDim) }, end = {
                Row {
                    if (count.steps > 0u) Words(stepsShort(count), Modifier.padding(end = if (LocalNarrow.current) 0.dp else 12.dp).alignByBaseline(), color = p.textDim)
                    if (!LocalNarrow.current) Words(clockTime(t.timeMs), Modifier.alignByBaseline(), color = p.textDim)
                }
            }) { Words(if (known) AnnotatedString(message?.let { "${it.second}: " }.orEmpty()) + found(plainText(t.said)) else AnnotatedString("begun earlier"), color = if (known) p.textSoft else p.textDim) }
        }
        Hairline(Modifier.align(Alignment.BottomCenter))
    }
}

@Composable
private fun StepRow(v: OpenSession, steps: List<Step>, place: StepsPlace, query: String, over: Boolean, under: Boolean) {
    val calls = remember(steps) { steps.mapNotNull { v.view.item(it.item) } }
    if (calls.size > 1) {
        val line = "like" + steps[0].key
        val open = line in place.open
        Column {
            LikeLine(calls, v.session.cwd, open, over = over, under = under || open) { place.toggle(line) }
            if (open) calls.forEachIndexed { i, c -> One(v, steps[i], c, place, query, over = true, under = under || i < calls.lastIndex) }
        }
    } else calls.firstOrNull()?.let { One(v, steps[0], it, place, query, over, under) }
}

@Composable
private fun One(v: OpenSession, s: Step, c: Item, place: StepsPlace, query: String, over: Boolean, under: Boolean) {
    val open = s.key in place.open
    // Where the words are, if its own line does not have them.
    val where = remember(c, query) {
        val words = query.lowercase().split(' ').filter { it.isNotEmpty() }
        if (words.isEmpty() || words.all { it in c.text.lowercase() }) null
        else sequenceOf(c.result?.diff, c.detail, c.result?.text).filterNotNull().flatMap { it.lineSequence() }.firstOrNull { l -> words.any { it in l.lowercase() } }?.trim()
    }
    val agent = LocalTeam.current.startedBy(c)
    Box(if (s.key == place.gone) Modifier.wash(paint.surface) else Modifier) {
        if (agent != null) AgentLine(agent, over = over, under = under) else StepLine(c, v.session.cwd, open, over = over, under = under, where = where.takeIf { !open && !s.failed }) { place.toggle(s.key) }
    }
}

/** What was said between steps, on one line under a hairline: where in the task one is. A tap shows it whole. */
@Composable
private fun SaidBetween(v: OpenSession, s: Listed, first: Boolean, open: Boolean, toggle: () -> Unit) = Column {
    if (!first) Hairline(Modifier.padding(top = 8.dp))
    val item = remember(s) { v.view.item(s.item) }
    // Who, where it is not Claude.
    val who = when (item?.role) {
        Role.TOOL -> "asked: "
        Role.USER -> "you: "
        Role.MESSAGE -> LocalTeam.current.whose(item).second + ": "
        else -> ""
    }
    if (item == null || !open) Lines(Modifier.press("Show it whole", onClick = toggle), foot = 13.dp) { Line(Modifier.step(23.dp)) { Words(AnnotatedString(who) + found(plainText(s.said)), color = paint.textSoft) } }
    else Box(Modifier.press("Fold it", onClick = toggle)) {
        if (item.role == Role.TOOL) AskedLine(item, 23.dp)
        else Lines(foot = 13.dp) {
            if (who.isNotEmpty()) Line(Modifier.step(23.dp)) { Words(who.removeSuffix(": "), color = paint.textDim) }
            Markdown(item.text, if (who.isEmpty()) 23.dp else 24.dp)
        }
    }
}

@Composable
private fun Jump(word: String, up: Boolean, go: () -> Unit) = Row(Modifier.fillMaxHeight().press(onClick = go), verticalAlignment = Alignment.CenterVertically) {
    val arrow = @Composable { Glyph("down", paint.textSoft, Modifier.rotate(if (up) 180f else 0f)) }
    if (up) arrow()
    Words(word, Modifier.padding(start = if (up) 8.dp else 0.dp, end = if (up) 0.dp else 8.dp), color = paint.textSoft)
    if (!up) arrow()
}
