package me.leoank.saarthi

import android.os.SystemClock
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.Question
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.questionsOf

/** A request waiting on the person (docs/design, *When Claude asks*): the question with its answers
 *  numbered, or a call to allow or deny, as one list. [where] names the machine when it is shown
 *  away from its session, and then or with several questions one's own words are a line of it;
 *  under a session the prompt's line is that. [bounded], it keeps to the height it is given: what is asked
 *  scrolls, and what allows, denies or answers stays in sight. Once it is answered it is dim until the hub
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
) = key(p.id) {
    val question = p.questions.isNotEmpty()
    val taken = model.taken(p)
    val tight = bounded && tight()
    val act = { what: () -> Unit -> if (!taken && settling.ready()) what() }
    Column(modifier.alpha(if (taken) 0.45f else 1f).then(if (taken) Modifier.semantics { disabled() } else Modifier)) {
        if (tight) Shoulders(if (question) Pane.Asks else Pane.NeedsYou)
        else if (headline) Headline(if (question) Pane.Asks else Pane.NeedsYou, Modifier.padding(top = if (edge) 0.dp else 16.dp), note = if (taken) "taken" else shortAge(p.createdMs), count = false, edge = edge)
        if (!where.isNullOrEmpty()) Lines { Line(Modifier.step(20.dp)) { Words("$where, ${if (taken) "taken" else shortAge(p.createdMs)}", color = paint.textDim) } }
        if (question) QuestionForm(p.questions, model.reply(p.id), bounded, niche && !tight, own = !prompt, act) { model.answer(p, it) }
        else PermissionForm(p, model.reply(p.id), bounded, niche && !tight, act, allow = { model.allow(p) }, deny = { model.deny(p, it) })
        if (others != null && !(tight && WindowInsets.isImeVisible)) Lines(Modifier.press("The next that waits", onClick = others.second), foot = 15.dp, hang = true) {
            Line(Modifier.step(21.dp), end = { Glyph("next", paint.attention, Modifier.padding(end = Guide.Bearing).beside()) }) { Words("and ${others.first} more wait" + if (others.first == 1) "s" else "", color = paint.attention) }
        }
    }
}

/** A question the transcript shows open while the hub holds none (phase item 26): answered
 *  here for a session under saarthi run, by the node typing into Claude Code's dialog at its
 *  terminal (item 27); another's is answered at its terminal. */
@Composable
fun OpenQuestionCard(model: AgentsModel, s: SessionInfo, questionsJson: String, modifier: Modifier = Modifier) {
    val questions = remember(questionsJson) { questionsOf(questionsJson) }
    if (questions.isEmpty()) return
    val settling = remember { Settling(SystemClock::uptimeMillis) }
    settling.show(listOf(questionsJson))
    Column(modifier) {
        if (tight()) Shoulders(Pane.Asks) else Headline(Pane.Asks, edge = true, note = if (LocalNarrow.current) "terminal" else "at its terminal")
        if (s.wrapped) QuestionForm(questions, model.reply("${s.nodeId}/${s.id}/${questionsJson.hashCode()}"), bounded = true, niche = true, own = true, act = { if (settling.ready()) it() }) { model.answerQuestion(s, it) }
        else Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            questions.forEachIndexed { i, q -> Asked(q.question, first = i == 0, niche = i == 0) }
            Lines { Line(Modifier.step(15.dp)) { Words("Answer it at its terminal: only a session under saarthi run is answered from here.", color = paint.textDim, lines = 3) } }
        }
    }
}

/** What is asked, with the sign of what waits when it is the first, in the [niche] or without; over it what
 *  it is about, and whether [several] answers may be chosen. */
@Composable
private fun Asked(text: String, first: Boolean, niche: Boolean, about: String = "", several: Boolean = false) = Lines(foot = if (tight()) 5.dp else 19.dp) {
    Row(Modifier.step(if (first && !tight()) 35.dp else 21.dp).padding(end = Guide.Right - Guide.Bearing), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width((if (niche) Guide.BroadText else Guide.Text) - Guide.Bearing).centredOn(if (niche) Guide.Broad else Guide.Sign)) { if (niche) Niche() else if (first) SignMark(Sign.NeedsYou) }
        Column(Modifier.weight(1f)) {
            val over = listOf(about.trim().lowercase(), if (several) "pick several" else "").filter { it.isNotEmpty() }.joinToString(", ")
            if (over.isNotEmpty()) Words(over, color = paint.textDim, lines = 2)
            Words(text, strong = true, lines = MANY)
        }
    }
}

/** One answer of the list: its number, which is what one would type in a terminal, and under it
 *  what it means. Chosen, it has the crimson leaf. */
@Composable
private fun Answer(number: Int, label: String, meaning: String, note: String = "", chosen: Boolean = false, onClick: () -> Unit) {
    val p = paint
    val more = meaning.isNotBlank()
    Lines(Modifier.press(onClick = onClick).semantics { selected = chosen }, foot = if (more) 11.dp else 19.dp, hang = true) {
        Line(
            Modifier.step(if (more) 21.dp else 29.dp),
            sign = { Words("$number", color = p.attention, strong = true) },
            end = {
                Row {
                    if (note.isNotEmpty()) Words(note, Modifier.alignByBaseline(), color = p.textDim)
                    if (chosen) SignMark(Sign.Here, Modifier.padding(start = 8.dp).beside().alignByBaseline(), back = true)
                }
            },
        ) { Words(label, strong = true, lines = 3) }
        if (more) Line(Modifier.step(20.dp)) { Words(meaning, color = p.textDim, lines = MANY) }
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

@Composable
private fun ColumnScope.PermissionForm(p: PendingInfo, reply: Reply, bounded: Boolean, niche: Boolean, act: (() -> Unit) -> Unit, allow: () -> Unit, deny: (String) -> Unit) {
    Column(within(bounded).padding(bottom = 11.dp)) {
        Asked("Allow ${p.toolName}?", first = true, niche)
        // Wrapped whatever the choice for code: all of it has to be seen before it is allowed.
        Lines { CodeBlock(p.summary.ifBlank { p.toolInputJson }, Modifier.step(24.dp), wrap = true) }
    }
    if (bounded && low() && !reply.denying) Row {
        Box(Modifier.weight(1f)) { Answer(1, "allow", "") { act(allow) } }
        Box(Modifier.weight(1f)) { Answer(2, "deny", "") { act { reply.denying = true } } }
    } else {
        Answer(1, "allow", "") { act(allow) }
        if (!reply.denying) Answer(2, "deny", "", note = "and say why") { act { reply.denying = true } }
        else OwnWords(reply.why, { reply.why = it }, "why not? Claude sees it", send = { act { deny(reply.why.trim()) } }, label = "Deny")
    }
}

/** What scrolls within the height that is left, [bounded]; as high as it is where the list it stands in
 *  scrolls. */
@Composable
private fun ColumnScope.within(bounded: Boolean): Modifier =
    if (bounded) Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()) else Modifier

/** Claude marks the option it recommends with this, as Claude Code's dialog shows it. */
private const val RECOMMENDED = "(Recommended)"

/** The questions with their answers. A single question with a single answer goes with one tap;
 *  otherwise each is chosen and all go with *answer*. [own]: one's own words are a line under
 *  each question. */
@Composable
private fun ColumnScope.QuestionForm(questions: List<Question>, reply: Reply, bounded: Boolean, niche: Boolean, own: Boolean, act: (() -> Unit) -> Unit, submit: (Map<String, List<String>>) -> Unit) {
    val chosen = reply.chosen
    val words = reply.words
    val oneTap = questions.size == 1 && !questions[0].multiSelect
    fun send() = act { submit(questions.associate { q ->
        val typed = words[q.question].orEmpty().trim()
        q.question to if (typed.isNotEmpty()) listOf(typed) else chosen[q.question].orEmpty()
    }) }
    Column(within(bounded)) {
        questions.forEachIndexed { n, q ->
            Asked(q.question, first = n == 0, niche && n == 0, q.header, q.multiSelect)
            q.options.forEachIndexed { i, option ->
                val recommended = option.trimEnd().endsWith(RECOMMENDED)
                val picked = option in chosen[q.question].orEmpty()
                Answer(
                    i + 1,
                    if (recommended) option.trimEnd().removeSuffix(RECOMMENDED).trimEnd() else option,
                    q.descriptions.getOrNull(i).orEmpty(),
                    note = if (recommended) "recommended" else "",
                    chosen = picked,
                ) {
                    if (oneTap) return@Answer act { submit(mapOf(q.question to listOf(option))) }
                    words[q.question] = ""
                    val now = chosen[q.question].orEmpty()
                    chosen[q.question] = when {
                        picked -> now - option
                        q.multiSelect -> now + option
                        else -> listOf(option)
                    }
                }
            }
            if (own) {
                val typed = words[q.question].orEmpty()
                OwnWords(typed, { words[q.question] = it; if (it.isNotBlank()) chosen.remove(q.question) }, "or your own words", send = if (oneTap && typed.isNotBlank()) ::send else null)
            }
        }
    }
    if (!oneTap) {
        val answered = questions.all { q -> words[q.question].orEmpty().isNotBlank() || chosen[q.question].orEmpty().isNotEmpty() }
        val count = questions.sumOf { q -> if (words[q.question].orEmpty().isNotBlank()) 1 else chosen[q.question].orEmpty().size }
        Hairline()
        Act("answer", if (answered) "$count chosen" else if (enlarged) "" else "choose first", icon = "enter", enabled = answered, onClick = ::send)
    }
}
