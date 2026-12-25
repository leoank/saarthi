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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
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
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Step
import uniffi.saarthi_core.StepCount
import uniffi.saarthi_core.ToolKind
import uniffi.saarthi_core.ToolResult
import uniffi.saarthi_core.isEditTool

/** What a session's conversation shows now, for what stands beside it and the ways through it. */
internal class Reading {
    /** The turn at the foot of what is seen, by its start. */
    var turn by mutableStateOf<ULong?>(null)
    /** The prompt that began it. */
    var prompt by mutableStateOf("")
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
internal fun StepLine(call: Item, cwd: String, open: Boolean, gap: Dp = STEP, over: Boolean = false, under: Boolean = false, toggle: () -> Unit) {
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
        ) { Words(found(if (call.kind == ToolKind.OTHER || call.kind == ToolKind.TODO || call.kind == ToolKind.AGENT) said(call, headline) else headline), color = ink, lines = if (open) MANY else 1) }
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

/** What the list of steps is sifted by. */
private enum class Sift(val said: String) { All("all"), Edits("edits"), Failed("failed"), Agents("agents") }

/** Where in the steps one is, kept while their sheet is closed: which are open, and which was gone to. */
internal class StepsPlace {
    val open = mutableStateListOf<ULong>()
    var gone by mutableStateOf<ULong?>(null)
    /** The stretch that was asked for, by its first step or what comes before it. */
    var asked by mutableStateOf<ULong?>(null)
}

/** A turn's steps, one line each, with what Claude said between them: in a sheet over the
 *  conversation, or in a pane beside it. Words at its head sift them, and two at its foot go from
 *  failure to failure. */
@Composable
internal fun StepsList(v: OpenSession, turn: ULong, prompt: String, running: Boolean, place: StepsPlace, modifier: Modifier = Modifier, close: (() -> Unit)? = null) {
    val p = paint
    val scope = rememberCoroutineScope()
    val list = remember(turn) { LazyListState() }
    var sift by remember(turn) { mutableStateOf(Sift.All) }
    val steps = remember(v.version, turn) { v.view.steps(turn) }
    val count = remember(v.version, turn) { v.view.countSteps(turn) }
    val shown = remember(steps, sift) {
        steps.filter {
            when (sift) {
                Sift.All -> true
                Sift.Edits -> it.said == null && isEditTool(it.kind)
                Sift.Failed -> it.failed
                Sift.Agents -> it.kind == ToolKind.AGENT
            }
        }
    }
    // While it runs the list keeps to its end, as the conversation does, until the person goes up.
    var stick by remember(turn) { mutableStateOf(running) }
    var dragged by remember(turn) { mutableStateOf(false) }
    LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) dragged = true } }
    LaunchedEffect(list.isScrollInProgress) {
        if (!list.isScrollInProgress && dragged) {
            dragged = false
            stick = !list.canScrollForward
        }
    }
    LaunchedEffect(shown.size, turn) { if (stick && shown.isNotEmpty()) list.scrollToItem(shown.lastIndex) }
    LaunchedEffect(place.asked, shown) {
        val to = place.asked ?: return@LaunchedEffect
        val at = shown.indexOfFirst { it.seq >= to && it.said == null }
        place.asked = null
        if (at >= 0) { stick = false; scope.launch { list.animateScrollToItem(at) } }
    }
    /** To the next failure from the last one gone to, while that is in sight, else from the top of what is. */
    fun fail(by: Int) {
        val fails = shown.indices.filter { shown[it].failed }
        val gone = shown.indexOfFirst { it.seq == place.gone }.takeIf { g -> list.layoutInfo.visibleItemsInfo.any { it.index == g } }
        val from = gone ?: if (by > 0) list.firstVisibleItemIndex - 1 else list.firstVisibleItemIndex
        val to = (if (by > 0) fails.firstOrNull { it > from } else fails.lastOrNull { it < from }) ?: return
        stick = false
        place.gone?.let { place.open.remove(it) }
        place.gone = shown[to].seq
        if (shown[to].seq !in place.open) place.open.add(shown[to].seq)
        scope.launch { list.animateScrollToItem((to - 1).coerceAtLeast(0)) }
    }
    Column(modifier) {
        Lines(foot = 9.dp) {
            Line(Modifier.step(34.dp), end = close?.let { { GlyphButton("down", "Close the steps", p.textSoft, before = 24.dp, after = Guide.Bearing, modifier = Modifier.beside(), onClick = it) } }) {
                Row {
                    Words("steps", Modifier.alignByBaseline(), strong = true)
                    Words(prompt.replace('\n', ' '), Modifier.padding(start = 17.dp).alignByBaseline(), color = p.textDim)
                }
            }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Guide.Margin - Guide.Bearing), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            for ((s, n) in listOf(Sift.All to count.steps, Sift.Edits to count.edits, Sift.Failed to count.failed, Sift.Agents to count.agents)) {
                if (s == Sift.All || n > 0u) Quiet("${s.said} $n", null, Modifier.padding(vertical = 14.dp), on = s == sift) { sift = s }
            }
        }
        LazyColumn(state = list, contentPadding = PaddingValues(bottom = 16.dp), modifier = Modifier.weight(1f).fillMaxWidth()) {
            itemsIndexed(shown, key = { i, s -> "${s.seq}-${shown.subList(0, i).count { it.seq == s.seq }}" }) { i, s ->
                val said = s.said
                if (said != null) SaidBetween(said, first = i == 0)
                else StepRow(v, s, place, over = i > 0 && shown[i - 1].said == null, under = i < shown.lastIndex && shown[i + 1].said == null)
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

@Composable
private fun StepRow(v: OpenSession, s: Step, place: StepsPlace, over: Boolean, under: Boolean) {
    val call = remember(s) { v.view.item(s.item) } ?: return
    val open = s.seq in place.open
    Box(if (s.seq == place.gone) Modifier.wash(paint.surface) else Modifier) {
        StepLine(call, v.session.cwd, open, over = over, under = under) { if (open) place.open.remove(s.seq) else place.open.add(s.seq) }
    }
}

/** What was said between steps, on one dim line under a hairline: where in the task one is. */
@Composable
private fun SaidBetween(said: String, first: Boolean) = Column {
    if (!first) Hairline(Modifier.padding(top = 8.dp))
    Lines(foot = 11.dp) { Line(Modifier.step(21.dp)) { Words(said, color = paint.textDim) } }
}

@Composable
private fun Jump(word: String, up: Boolean, go: () -> Unit) = Row(Modifier.fillMaxHeight().press(onClick = go), verticalAlignment = Alignment.CenterVertically) {
    val arrow = @Composable { Glyph("down", paint.textSoft, Modifier.rotate(if (up) 180f else 0f)) }
    if (up) arrow()
    Words(word, Modifier.padding(start = if (up) 8.dp else 0.dp, end = if (up) 0.dp else 8.dp), color = paint.textSoft)
    if (!up) arrow()
}
