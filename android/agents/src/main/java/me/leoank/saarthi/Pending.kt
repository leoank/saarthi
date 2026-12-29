package me.leoank.saarthi

import android.os.SystemClock
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.Question
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.shownText

/** A request waiting on the person (docs/design, *When Claude asks*): the question with its answers
 *  numbered, or a call to allow or deny, as one list. [where] names the machine when it is shown
 *  away from its session, and then or with several questions one's own words are a line of it;
 *  under a session the prompt's line is that. [bounded], it keeps to the height it is given: what is asked
 *  scrolls, and what allows, denies or answers stays in sight. Once it is answered the other answers step back until the hub
 *  has closed it, and what has just come under the finger takes no touch ([settling]). */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PendingCard(
    model: AgentsModel,
    p: PendingInfo,
    where: String?,
    settling: Settling,
    modifier: Modifier = Modifier,
    bounded: Boolean = false,
    headline: Boolean = true,
    /** The prompt's own line stands under it and takes one's own words. */
    prompt: Boolean = false,
    /** In the niche's light, which a page has once: not for one request of several. */
    niche: Boolean = true,
    /** The first under a conversation: its headline is the edge between the two. */
    edge: Boolean = false,
    /** How many others wait on the same session, and the way to the next of them. */
    others: Pair<Int, () -> Unit>? = null,
    /** Of a session that another one started: whoever watches that one would wait there in vain. */
    from: Boolean = false,
) = key(p.id) {
    val question = p.questions.isNotEmpty()
    val taken = model.taken(p)
    val tight = bounded && tight()
    val act = { what: () -> Unit -> if (!taken && settling.ready()) what() }
    val view = LocalView.current
    val gone by animateFloatAsState(if (taken) 1f else 0f, Moves.of(Tokens.Motion.Shut), label = "taken")
    CompositionLocalProvider(LocalShut provides { gone }, LocalTouched provides remember { Touched() }) { Column(modifier.then(if (taken) Modifier.semantics { disabled() } else Modifier)) {
        if (!tight && headline) Headline(if (question) Pane.Asks else Pane.NeedsYou, Modifier.padding(top = if (edge) 0.dp else 16.dp), note = if (taken) "taken" else if (p.questions.size > 1) where(model.reply(p.id), p.questions) else shortAge(p.createdMs), count = false, edge = edge)
        if (!where.isNullOrEmpty()) Lines { Line(Modifier.step(20.dp)) { Words("${shownName(where)}, ${if (taken) "taken" else shortAge(p.createdMs)}", color = paint.textDim) } }
        // With large letters it would push away what is asked; the head says from whom it is.
        if (from && !tight && !enlarged) Lines(foot = 0.dp) { Line(Modifier.step(27.dp)) { Words("Only you can answer this, not its starter.", color = paint.textSoft) } }
        if (question) QuestionForm(p.questions, model.reply(p.id), bounded, niche && !tight, own = !prompt, act) { view.tick(); model.answer(p, it) }
        else PermissionForm(p, model.reply(p.id), bounded, niche && !tight, act, allow = { view.tick(); model.allow(p) }, deny = { view.refuse(); model.deny(p, it) })
        if (others != null && !(tight && WindowInsets.isImeVisible)) Lines(Modifier.press("The next that waits", onClick = others.second), foot = 15.dp, hang = true) {
            Line(Modifier.step(21.dp), end = { Glyph("next", paint.attention, Modifier.padding(end = Guide.Bearing).beside()) }) { Words("and ${others.first} more wait" + if (others.first == 1) "s" else "", color = paint.attention) }
        }
    } }
}

/** Which answer was touched last: it stays bright while the others step back. */
private class Touched { var number by mutableIntStateOf(0) }

private val LocalTouched = compositionLocalOf { Touched() }

/** Which of how many. */
private fun where(reply: Reply, questions: List<Question>): String = if (reply.at < questions.size) "${reply.at + 1} of ${questions.size}" else "all ${questions.size}"

/** A question the transcript shows open while the hub holds none (phase item 26): answered
 *  here for a session under saarthi run, by the node typing into Claude Code's dialog at its
 *  terminal (item 27); another's is answered at its terminal. */
@Composable
fun OpenQuestionCard(model: AgentsModel, s: SessionInfo, questions: List<Question>, modifier: Modifier = Modifier) {
    val settling = remember { Settling(SystemClock::uptimeMillis) }
    settling.show(questions.map { it.question })
    val view = LocalView.current
    Column(modifier) {
        if (!tight()) Headline(Pane.Asks, edge = true, note = if (LocalNarrow.current) "terminal" else "at its terminal")
        if (s.caps.dialogs) QuestionForm(questions, model.reply("${s.nodeId}/${s.id}/${questions.hashCode()}"), bounded = true, niche = true, own = true, act = { if (settling.ready()) it() }) { view.tick(); model.answerQuestion(s, it) }
        else Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            questions.forEachIndexed { i, q -> Asked(q.question, first = i == 0, niche = i == 0) }
            Lines { Line(Modifier.step(15.dp)) { Words("Answer it at its terminal: only a session under saarthi run is answered from here.", color = paint.textDim, lines = 3) } }
        }
    }
}

/** What is asked, with the sign of what waits when it is the first, in the [niche] or without; over it what
 *  it is about, and whether [several] answers may be chosen. */
@Composable
internal fun Asked(text: String, first: Boolean, niche: Boolean, about: String = "", several: Boolean = false, named: Boolean = false) = Lines(foot = if (tight()) 5.dp else 19.dp) {
    Row(Modifier.step(if (first && !tight()) (if (niche) (if (named) 36.dp else 46.dp) else if (named) 25.dp else 35.dp) else 21.dp).padding(end = Guide.Right - Guide.Bearing), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width((if (niche) Guide.BroadText else Guide.Text) - Guide.Bearing).centredOn(if (niche) Guide.Broad else Guide.Sign)) { if (niche) Niche() else if (first) SignMark(Sign.NeedsYou) }
        Column(Modifier.weight(1f)) {
            val over = listOf(about.trim().lowercase(), if (several) "pick several" else "").filter { it.isNotEmpty() }.joinToString(", ")
            if (over.isNotEmpty()) Words(shownName(over), color = paint.textDim, lines = 2)
            Words(shownText(text), strong = true, lines = MANY)
        }
    }
}

/** One answer of the list: its number, which is what one would type in a terminal, and under it
 *  what it means. Chosen, it has the crimson leaf. */
@Composable
internal fun Answer(number: Int, label: String, meaning: String, note: String = "", chosen: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val p = paint
    val more = meaning.isNotBlank()
    val gone = LocalShut.current
    val touched = LocalTouched.current
    Lines(Modifier.graphicsLayer { if (!chosen && touched.number != number) alpha = 1 - 0.7f * gone() }.press(enabled = enabled) { touched.number = number; onClick() }.semantics { selected = chosen }, foot = if (more) 11.dp else 19.dp, hang = true) {
        Line(
            Modifier.step(if (more) 21.dp else 29.dp),
            sign = { Words("$number", color = if (enabled) p.attention else p.textDim, strong = true) },
            end = {
                Row {
                    if (note.isNotEmpty()) Words(note, Modifier.alignByBaseline(), color = p.textDim)
                    if (chosen) SignMark(Sign.Here, Modifier.padding(start = 8.dp).beside().alignByBaseline(), back = true)
                }
            },
        ) { Words(shownText(label), color = if (enabled) p.text else p.textDim, strong = true, lines = 3) }
        if (more) Line(Modifier.step(20.dp)) { Words(shownText(meaning), color = p.textDim, lines = MANY) }
    }
}

/** One's own words as the last of the list, behind the prompt's chevron. */
@Composable
private fun OwnWords(text: String, onText: (String) -> Unit, hint: String, send: (() -> Unit)?, label: String = "Answer") {
    var field by remember { mutableStateOf(TextFieldValue(text)) }
    if (field.text != text) field = TextFieldValue(text)
    Lines(foot = 19.dp) {
        ButtonLine(
            Modifier.step(29.dp),
            sign = { GlyphSign("prompt", paint.text) },
            buttons = { if (send != null) GlyphButton("enter", label, paint.text, onClick = send) },
        ) { Writing(field, { field = it; onText(it.text) }, hint, Modifier.padding(end = if (send == null) Guide.Right else 0.dp), waits = false) }
    }
}

/** How much height is left over the keyboard, in dp of the letters' size: what a request may take of a
 *  session's screen goes by it. */
@Composable
private fun height(): Float {
    val density = LocalDensity.current
    val window = LocalWindowInfo.current.containerSize.height
    val ime = WindowInsets.ime
    val left by remember(density, window) { derivedStateOf { with(density) { (window - ime.getBottom(this)).toDp().value / fontScale } } }
    return left
}

/** Little: what allows and what denies stand beside each other, and the request may take all of it. */
@Composable
internal fun low(): Boolean = height() < 640

/** So little, with large letters, that all steps aside but what is asked, its answers and the line. */
@Composable
internal fun tight(): Boolean = height() < 450

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ColumnScope.PermissionForm(p: PendingInfo, reply: Reply, bounded: Boolean, niche: Boolean, act: (() -> Unit) -> Unit, allow: () -> Unit, deny: (String) -> Unit) {
    // What is in view for the first time when its end comes takes no touch for a moment either.
    val since = remember(reply.seen) { SystemClock.uptimeMillis() }
    val allowed = { if (reply.seen && SystemClock.uptimeMillis() - since >= Settling.WAIT) act(allow) }
    AskedCall(p, reply, niche, if (bounded) Modifier.weight(1f, fill = false) else Modifier.heightIn(max = 400.dp))
    if (bounded && low() && !reply.denying) Row {
        Box(Modifier.weight(1f)) { Answer(1, "allow", "", enabled = reply.seen, onClick = allowed) }
        Box(Modifier.weight(1f)) { Answer(2, "deny", "") { act { reply.denying = true } } }
    } else {
        // While one writes why not it steps aside, so that it is not met by mistake.
        if (!(reply.denying && WindowInsets.isImeVisible)) Answer(1, "allow", "", note = if (!reply.seen) (if (enlarged) "once seen" else "once the rest was seen") else if (p.sandboxOff && !enlarged) "without its sandbox" else "", enabled = reply.seen, onClick = allowed)
        if (!reply.denying) Answer(2, "deny", "", note = "and say why") { act { reply.denying = true } }
        else OwnWords(reply.why, { reply.why = it }, "deny, and say what to do instead", send = { act { deny(reply.why.trim()) } }, label = "Deny")
    }
}

/** What scrolls within the height that is left, [bounded]; as high as it is where the list it stands in
 *  scrolls. */
@Composable
private fun ColumnScope.within(bounded: Boolean): Modifier =
    if (bounded) Modifier.weight(1f, fill = false).scrolls() else Modifier

/** Scrolls, with a hairline at its foot while there is more under it. */
@Composable
private fun Modifier.scrolls(): Modifier {
    val state = rememberScrollState()
    val rule = paint.rule
    return drawWithContent {
        drawContent()
        if (state.canScrollForward) drawRect(rule, Offset(Guide.Margin.toPx(), size.height - 1.dp.toPx()), Size(size.width - (Guide.Margin + Guide.Right).toPx(), 1.dp.toPx()))
    }.verticalScroll(state)
}

/** Claude marks the option it recommends with this, as Claude Code's dialog shows it. */
private const val RECOMMENDED = "(Recommended)"

/** The questions with their answers. A single question with a single answer goes with one tap, and one with several by *answer*.
 *  Several questions are asked one at a time (docs/design, *When Claude asks*): over each stand the names of all, an
 *  answer goes on to the next, and the last page has all of them with their answers, which go together. [own]: one's own
 *  words are a line under the answers; else they are written on the prompt's line. */
@Composable
private fun ColumnScope.QuestionForm(questions: List<Question>, reply: Reply, bounded: Boolean, niche: Boolean, own: Boolean, act: (() -> Unit) -> Unit, submit: (Map<String, List<String>>) -> Unit) {
    if (questions.size == 1) {
        val q = questions[0]
        val send = { act { submit(reply.answers(questions)) } }
        Column(within(bounded)) {
            AnswersOf(q, reply, niche, own, about = q.header, go = if (!q.multiSelect && reply.answered(q)) send else null) { if (q.multiSelect) reply.pick(q, it) else act { submit(mapOf(q.question to listOf(it))) } }
        }
        if (q.multiSelect) {
            Hairline()
            Ends("answer", if (reply.answered(q)) "${reply.answers(questions).getValue(q.question).size} chosen" else if (enlarged) "" else "choose first", enabled = reply.answered(q), felt = false, onClick = send)
        }
        return
    }
    // A tap that was meant for the question before is none for the one that took its place.
    val settling = remember { Settling(SystemClock::uptimeMillis) }
    settling.show(listOf("${reply.at}"))
    val now = { what: () -> Unit -> act { if (settling.ready()) what() } }
    val names = remember(questions) { namesOf(questions).map(::shownName) }
    Names(questions, names, reply, one = enlarged || bounded && low()) { i -> act { reply.at = i } }
    AnimatedContent(
        reply.at,
        if (bounded) Modifier.weight(1f, fill = false) else Modifier,
        transitionSpec = {
            val way = if (targetState > initialState) 1 else -1
            (fadeIn(Moves.of(Tokens.Motion.Page / 2, Tokens.Motion.Page / 2)) + slideInHorizontally(Moves.of(Tokens.Motion.Page)) { way * it / 7 }) togetherWith (fadeOut(Moves.of(Tokens.Motion.Page / 2)) + slideOutHorizontally(Moves.of(Tokens.Motion.Page)) { -way * it / 7 })
        },
        label = "question",
    ) { at ->
        Column(if (bounded) Modifier.scrolls() else Modifier) {
            val q = questions.getOrNull(at)
            if (q != null) AnswersOf(q, reply, niche, own, named = true, go = if (reply.answered(q)) ({ now { reply.goOn(questions) } }) else null) { now { reply.pick(q, it); if (!q.multiSelect) reply.goOn(questions) } }
            else questions.forEachIndexed { i, each -> Overlooked(names[i], each, reply) { now { reply.at = i } } }
        }
    }
    val q = questions.getOrNull(reply.at)
    val next = reply.next(questions)
    if (q == null) questions.count { !reply.answered(it) }.let { open -> Ends("answer", if (open > 0) "$open still open" else "", enabled = open == 0, felt = false) { now { submit(reply.answers(questions)) } } }
    else if (q.multiSelect) Ends("go on", if (!reply.answered(q)) "choose first" else if (next < questions.size) "to ${names[next]}" else "to look it over", enabled = reply.answered(q), felt = false) { now { reply.goOn(questions) } }
}

/** All the questions by name, over the one that is shown: a tick for one that is answered, a dot for one that is open, and a line under this one.
 *  A touch goes to any. They go on in a second line, or where there is little room, in [one] that scrolls. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Names(questions: List<Question>, names: List<String>, reply: Reply, one: Boolean, go: (Int) -> Unit) {
    val p = paint
    val each = @Composable {
        questions.forEachIndexed { i, q ->
            val here = i == reply.at
            val done = reply.answered(q)
            val show = remember { BringIntoViewRequester() }
            if (one) LaunchedEffect(here) { if (here) show.bringIntoView() }
            Row(
                Modifier.height(48.dp * grown).bringIntoViewRequester(show).press("Go to it") { go(i) }.padding(end = if (one) 24.dp else 0.dp).semantics(mergeDescendants = true) { selected = here; stateDescription = if (done) "answered" else "still open" },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Words(if (done) "✓" else "·", Modifier.width(14.dp * grown).clearAndSetSemantics {}, color = if (done) p.text else p.textDim, strong = done)
                Words(names[i], (if (one) Modifier else Modifier.weight(1f, fill = false)).drawBehind { if (here) drawRect(p.attention, Offset(1.dp.toPx(), size.height + 2.dp.toPx()), Size(size.width - 2.dp.toPx(), 1.dp.toPx())) }, color = if (here) p.text else if (done) p.textSoft else p.textDim, strong = here)
            }
        }
    }
    val beside = Modifier.padding(start = Guide.Margin - Guide.Bearing, end = Guide.Right - Guide.Bearing, top = 4.dp)
    if (one) Row(Modifier.horizontalScroll(rememberScrollState()).then(beside)) { each() }
    else FlowRow(beside.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) { each() }
}

/** One of several on the last page: its name and what was answered, which a touch changes. */
@Composable
private fun Overlooked(name: String, q: Question, reply: Reply, change: () -> Unit) {
    val p = paint
    val done = reply.answered(q)
    Lines(Modifier.press("Change it", onClick = change), foot = 13.dp) {
        Line(Modifier.step(23.dp), end = { Glyph("next", p.textDim, Modifier.padding(end = Guide.Bearing).beside()) }) { Words(if (done) name else "$name, still open", color = if (done) p.textDim else p.attention) }
        Line(Modifier.step(20.dp)) { Words(shownText(if (done) reply.answers(listOf(q)).getValue(q.question).joinToString(", ", transform = ::plain) else q.question), strong = done, color = if (done) p.text else p.textSoft, lines = 3) }
    }
}

private fun plain(option: String) = option.trimEnd().removeSuffix(RECOMMENDED).trimEnd()

/** A question, its answers by their numbers, and one's own words. [go]: with what is chosen or written. */
@Composable
private fun AnswersOf(q: Question, reply: Reply, niche: Boolean, own: Boolean, about: String = "", named: Boolean = false, go: (() -> Unit)? = null, pick: (String) -> Unit) {
    val typed = reply.words[q.question].orEmpty()
    Asked(q.question, first = true, niche, about, q.multiSelect, named)
    q.options.forEachIndexed { i, option ->
        Answer(i + 1, plain(option), q.descriptions.getOrNull(i).orEmpty(), note = if (plain(option) != option.trimEnd()) "recommended" else "", chosen = option in reply.chosen[q.question].orEmpty()) { pick(option) }
    }
    if (own) OwnWords(typed, { reply.words[q.question] = it; if (it.isNotBlank()) reply.chosen.remove(q.question) }, "or your own words", send = if (typed.isNotBlank()) go else null)
    else if (typed.isNotBlank()) Lines(Modifier.semantics { selected = true }, foot = 19.dp) {
        Line(Modifier.step(29.dp), sign = { GlyphSign("prompt", paint.text) }, end = { SignMark(Sign.Here, Modifier.beside(), back = true) }) { Words(typed, strong = true, lines = MANY) }
    }
}
