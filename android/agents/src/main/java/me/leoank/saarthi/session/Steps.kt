package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Step
import uniffi.saarthi_core.StepCount
import uniffi.saarthi_core.StepKind
import uniffi.saarthi_core.isEditTool

/** What a session's conversation shows now, for what stands under and beside it. */
internal class Reading {
    /** The turn at the foot of what is seen, by its start. */
    var turn by mutableStateOf<ULong?>(null)
    /** The prompt that began it. */
    var prompt by mutableStateOf("")
    /** Goes to the end, while the person is away from it. */
    var latest by mutableStateOf<(() -> Unit)?>(null)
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

/** The line a stretch of steps folds under, between one thing Claude said and the next. */
@Composable
internal fun Stretch(count: StepCount, open: Boolean, gap: Dp, toggle: () -> Unit) =
    Fold(open, if (open) "Fold these steps" else "Show these steps", gap, toggle) { Words(stepsSaid(count), color = paint.textDim) }

/** A step on one line: what it touched, bright where it changed something and dim where it only
 *  looked, and what came of it. Why it failed stands under it. A tap opens it alone: its change, or
 *  what was asked and what came back. */
@Composable
internal fun StepLine(call: Item, result: Item?, cwd: String, open: Boolean, gap: Dp = 21.dp, toggle: () -> Unit) {
    val p = paint
    val edits = isEditTool(call.tool)
    // A path under the session's directory reads better without it.
    val headline = call.text.removePrefix(cwd.trimEnd('/') + "/")
    val changed = result?.diff ?: call.detail?.takeIf { edits }
    val files = remember(changed) { changed?.let { filesOf(it, cwd) }.orEmpty() }
    val failed = result?.error == true
    Lines(Modifier.press(if (open) "Fold it" else "Open it", enabled = result != null || call.detail != null, onClick = toggle), foot = 11.dp) {
        Line(
            Modifier.step(gap),
            end = when {
                failed -> ({ Words("failed", color = p.bad) })
                files.any { it.added + it.removed > 0 } -> ({ Count(files.sumOf { it.added }, files.sumOf { it.removed }) })
                result != null -> ({ outcome(result, call.tool).let { (few, color) -> Words(few, Modifier.widthIn(max = 150.dp), color = color) } })
                else -> null
            },
        ) {
            Words(
                found(if (edits) headline else said(call, headline)),
                color = if (edits) p.text else if (call.tool in LOOKS) p.textDim else p.textSoft,
                lines = if (open) MANY else 1,
            )
        }
        if (failed) Line(Modifier.step(20.dp)) { Words(found(whyFailed(result!!)), color = p.bad, lines = if (open) MANY else 1) }
        if (open) StepOpened(call, result, headline, files)
    }
}

private val LOOKS = setOf("Read", "Grep", "Glob", "WebSearch", "WebFetch", "ToolSearch")

/** The first line that says something: Claude Code puts a command's exit code before it. */
private fun whyFailed(result: Item): String {
    val lines = result.text.trim().lines().filter { it.isNotBlank() }
    return (lines.firstOrNull { !it.startsWith("Exit code ") } ?: lines.firstOrNull() ?: "it said nothing").trim()
}

/** A question Claude put to the person, and the answer: it is talk, and never folds away. */
@Composable
internal fun AskedLine(call: Item, result: Item?, gap: Dp) = Lines {
    Line(Modifier.step(gap)) { Words(found("asked: ${call.text}"), color = paint.textSoft, lines = MANY) }
    if (result != null) Line(Modifier.step(20.dp)) { Words(found(result.text.trim()), color = if (result.error) paint.bad else paint.text, lines = 6) }
}

/** Over the pane at the conversation's foot: how many steps the turn that is looked at took and how
 *  many failed. A tap, or a drag upwards, opens them. It is the closed edge of their sheet, so it lies on
 *  `surface`, and under it the ground is seen again before the pane's own line. */
@Composable
internal fun StepsLine(count: StepCount, open: () -> Unit) {
    val p = paint
    var up by remember { mutableStateOf(0f) }
    Column(
        Modifier
            .press("Show the steps", enabled = count.steps > 0u, onClick = open)
            .draggable(rememberDraggableState { up += it }, Orientation.Vertical, enabled = count.steps > 0u, onDragStarted = { up = 0f }, onDragStopped = { if (up < 0) open() }),
    ) {
        Lines(
            Modifier.background(p.surface).drawBehind { drawRect(p.textSoft, size = Size(size.width, 1.dp.toPx())) },
            foot = 14.dp,
        ) {
            Line(Modifier.step(26.dp), end = if (count.steps > 0u) ({ Glyph("down", p.text, Modifier.padding(end = Guide.Bearing).beside().rotate(180f)) }) else null) {
                if (count.steps > 0u) Words(stepsSaid(count, strong = true), color = p.textDim) else Words("no steps here", color = p.textDim)
            }
        }
        Spacer(Modifier.height(LEDGE))
    }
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
                Sift.Edits -> it.kind == StepKind.EDIT
                Sift.Failed -> it.failed
                Sift.Agents -> it.kind == StepKind.AGENT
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
        val at = shown.indexOfFirst { it.seq >= to && it.kind != StepKind.SAID }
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
                if (s.kind == StepKind.SAID) SaidBetween(s, first = i == 0) else StepRow(v, s, place)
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
private fun StepRow(v: OpenSession, s: Step, place: StepsPlace) {
    val call = remember(s) { v.view.item(s.item) } ?: return
    val result = remember(s) { s.result?.let { v.view.item(it) } }
    val open = s.seq in place.open
    Box(if (s.seq == place.gone) Modifier.wash(paint.surface) else Modifier) {
        StepLine(call, result, v.session.cwd, open) { if (open) place.open.remove(s.seq) else place.open.add(s.seq) }
    }
}

/** What was said between steps, on one dim line under a hairline: where in the task one is. */
@Composable
private fun SaidBetween(s: Step, first: Boolean) = Column {
    if (!first) Hairline(Modifier.padding(top = 8.dp))
    Lines(foot = 11.dp) { Line(Modifier.step(21.dp)) { Words(s.said, color = paint.textDim) } }
}

@Composable
private fun Jump(word: String, up: Boolean, go: () -> Unit) = Row(Modifier.fillMaxHeight().press(onClick = go), verticalAlignment = Alignment.CenterVertically) {
    val arrow = @Composable { Glyph("down", paint.textSoft, Modifier.rotate(if (up) 180f else 0f)) }
    if (up) arrow()
    Words(word, Modifier.padding(start = if (up) 8.dp else 0.dp, end = if (up) 0.dp else 8.dp), color = paint.textSoft)
    if (!up) arrow()
}
