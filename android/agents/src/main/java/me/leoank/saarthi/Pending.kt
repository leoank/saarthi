package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.Question
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.questionsOf
import uniffi.saarthi_core.typedAnswer

/** A request waiting on the person (docs/design, *When Claude asks*): the question with its answers
 *  numbered, or a call to allow or deny, as one list. [where] names the machine when it is shown
 *  away from its session, and then or with several questions one's own words are a line of it;
 *  under a session the prompt's line is that. What is asked scrolls within [maxBody], so that a
 *  long command or many answers never push the rest off the screen. */
@Composable
fun PendingCard(
    model: AgentsModel,
    p: PendingInfo,
    where: String?,
    modifier: Modifier = Modifier,
    maxBody: Dp = Dp.Unspecified,
    headline: Boolean = true,
    /** The prompt's own line stands under it and takes one's own words. */
    prompt: Boolean = false,
    /** In the niche's light, which a page has once: not for one request of several. */
    niche: Boolean = true,
    /** The first under a conversation: its headline is the edge between the two. */
    edge: Boolean = false,
) {
    val question = p.questions.isNotEmpty()
    Column(modifier) {
        if (headline) Headline(if (question) Pane.Asks else Pane.NeedsYou, Modifier.padding(top = if (edge) 0.dp else 16.dp), note = shortAge(p.createdMs), count = false, edge = edge)
        if (!where.isNullOrEmpty()) Lines { Line(Modifier.step(20.dp)) { Words("$where, ${shortAge(p.createdMs)}", color = paint.textDim) } }
        if (question) QuestionForm(p.questions, maxBody, niche, own = !prompt || typedAnswer(p, "1") == null) { model.answer(p, it) }
        else PermissionForm(p, maxBody, niche, allow = { model.allow(p) }, deny = { model.deny(p, it) })
    }
}

/** A question the transcript shows open while the hub holds none (phase item 26): answered
 *  here for a session under saarthi run, by the node typing into Claude Code's dialog at its
 *  terminal (item 27); another's is answered at its terminal. */
@Composable
fun OpenQuestionCard(model: AgentsModel, s: SessionInfo, questionsJson: String, modifier: Modifier = Modifier, maxBody: Dp = Dp.Unspecified) {
    val questions = remember(questionsJson) { questionsOf(questionsJson) }
    if (questions.isEmpty()) return
    Column(modifier) {
        Headline(Pane.Asks, edge = true, note = if (LocalNarrow.current) "terminal" else "at its terminal")
        if (s.wrapped) QuestionForm(questions, maxBody, niche = true, own = true) { model.answerQuestion(s, it) }
        else {
            questions.forEachIndexed { i, q -> Asked(q.question, first = i == 0, niche = i == 0) }
            Lines { Line(Modifier.step(15.dp)) { Words("Answer it at its terminal: only a session under saarthi run is answered from here.", color = paint.textDim, lines = 3) } }
        }
    }
}

/** What is asked, with the sign of what waits when it is the first, in the [niche] or without. */
@Composable
private fun Asked(text: String, first: Boolean, niche: Boolean) = Lines(foot = 19.dp) {
    Row(Modifier.step(if (first) 35.dp else 21.dp).padding(end = Guide.Right - Guide.Bearing), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width((if (niche) Guide.BroadText else Guide.Text) - Guide.Bearing).centredOn(if (niche) Guide.Broad else Guide.Sign)) { if (niche) Niche() else if (first) SignMark(Sign.NeedsYou) }
        Words(text, Modifier.weight(1f), strong = true, lines = MANY)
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

@Composable
private fun PermissionForm(p: PendingInfo, maxBody: Dp, niche: Boolean, allow: () -> Unit, deny: (String) -> Unit) {
    var denying by remember(p.id) { mutableStateOf(false) }
    Asked("Allow ${p.toolName}?", first = true, niche)
    Column(Modifier.capped(maxBody).padding(bottom = 11.dp)) {
        // Wrapped whatever the choice for code: all of it has to be seen before it is allowed.
        Lines { CodeBlock(p.summary.ifBlank { p.toolInputJson }, Modifier.step(24.dp), wrap = true) }
    }
    if (!denying) {
        Answer(1, "allow", "", onClick = allow)
        Answer(2, "deny", "", note = "and say why") { denying = true }
    } else {
        var why by remember { mutableStateOf("") }
        Answer(1, "allow", "", onClick = allow)
        OwnWords(why, { why = it }, "why not? Claude sees it", send = { deny(why.trim()) }, label = "Deny")
    }
}

/** At most [max] tall, scrolling within; unchanged without a cap, as in a list that scrolls
 *  itself (a scroll inside one has no height to scroll within). */
@Composable
private fun Modifier.capped(max: Dp): Modifier =
    if (max == Dp.Unspecified) this else heightIn(max = max).verticalScroll(rememberScrollState())

/** Claude marks the option it recommends with this, as Claude Code's dialog shows it. */
private const val RECOMMENDED = "(Recommended)"

/** The questions with their answers. A single question with a single answer goes with one tap;
 *  otherwise each is chosen and all go with *answer*. [own]: one's own words are a line under
 *  each question. */
@Composable
private fun QuestionForm(questions: List<Question>, maxBody: Dp, niche: Boolean, own: Boolean, submit: (Map<String, List<String>>) -> Unit) {
    val chosen = remember(questions) { mutableStateMapOf<String, List<String>>() }
    val words = remember(questions) { mutableStateMapOf<String, String>() }
    val oneTap = questions.size == 1 && !questions[0].multiSelect
    fun send() = submit(questions.associate { q ->
        val typed = words[q.question].orEmpty().trim()
        q.question to if (typed.isNotEmpty()) listOf(typed) else chosen[q.question].orEmpty()
    })
    Column(Modifier.capped(maxBody)) {
        questions.forEachIndexed { n, q ->
            Asked(q.question, first = n == 0, niche && n == 0)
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
                    words[q.question] = ""
                    if (oneTap) return@Answer submit(mapOf(q.question to listOf(option)))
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
        Act("answer", if (answered) "$count chosen" else "choose first", icon = "enter", enabled = answered, onClick = ::send)
    }
}
