package me.leoank.saarthi

import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.compose.ui.unit.sp
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onInterceptKeyBeforeSoftKeyboard
import androidx.compose.ui.input.key.type
import androidx.core.content.ContextCompat
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.saarthi_core.ModelList
import uniffi.saarthi_core.ClaudeTokenInfo
import uniffi.saarthi_core.ModelInUse
import uniffi.saarthi_core.QueuedPrompt
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.elapsed
import uniffi.saarthi_core.modeWord
import uniffi.saarthi_core.thousands
import uniffi.saarthi_core.Unanswered
import uniffi.saarthi_core.unansweredSays

/** The prompt (docs/design, *The prompt*): a pane without a box, its loudest thing the line one
 *  writes on. Its headline says निर्देश, or कार्यरत while an agent works, with what it does and
 *  *stop* on a line of its own; with a request waiting the pane is the request's, and this is its
 *  last answer. Under a hairline two halves: what it may do, and what thinks. */
@Composable
internal fun PromptBar(
    text: () -> String,
    onText: (String) -> Unit,
    stoppable: Boolean,
    busy: Boolean,
    waiting: Boolean,
    resuming: Boolean = false,
    answering: Boolean = false,
    outgoing: Boolean = false,
    reconnecting: Boolean = false,
    notSent: String? = null,
    modelInUse: ModelInUse? = null,
    pickModel: (() -> Unit)? = null,
    /** Claude Code's suggested next prompt (EXP-20261209-krtvaq), shown dim on the empty line
     *  with a word that takes it; empty when there is none. */
    suggestion: String = "",
    /** The permission mode in force, and how to switch it; null where it cannot be. */
    mode: String = "",
    pickMode: (() -> Unit)? = null,
    /** Which of the two was changed and no reply has taken yet. */
    modeChanged: Boolean = false,
    modelChanged: Boolean = false,
    /** Whether there is height for the two under the hairline. */
    controls: Boolean = true,
    /** Photos in the prompt (ADR-0071), and how more are added and one taken out; null
     *  where a prompt takes none. */
    photos: List<Attached> = emptyList(),
    attachPhotos: ((List<Uri>) -> Unit)? = null,
    detachPhoto: (Attached) -> Unit = {},
    /** The open session, for what it does now. */
    v: OpenSession? = null,
    /** It waits for its turn at a quota: whose, or empty where that is not known. */
    waits: String? = null,
    /** Its model does not answer: since when, and what the last try came to. */
    unanswered: Unanswered? = null,
    /** What stands between the pane's headline and its line: queued prompts, background shells. */
    more: @Composable () -> Unit = {},
    /** What the session takes at a `/`; null where nothing is asked. */
    slash: SlashMenu? = null,
    send: () -> Unit,
    stop: () -> Unit,
) {
    @Suppress("NAME_SHADOWING") val text = text()
    val p = paint
    val view = LocalView.current
    val sent = { view.tick(); send() }
    // The text with its cursor, so what is put in lands where the cursor is; a change from
    // outside (a draft restored, the bar cleared once sent) puts the cursor at the end.
    var field by remember { mutableStateOf(TextFieldValue(text, TextRange(text.length))) }
    if (field.text != text) field = TextFieldValue(text, TextRange(text.length))
    // Dictation (ADR-0070): the words land at the cursor, never sent by themselves.
    val dictation = rememberDictation { words ->
        val (t, cursor) = insertWords(field.text, field.selection.start, words)
        field = TextFieldValue(t, TextRange(cursor))
        onText(t)
    }
    val context = LocalContext.current
    // A tap listens until the next tap; a hold until it is let go (ADR-0074). The first
    // press asks for the microphone instead.
    val askMic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    fun micDown(): Boolean {
        val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        if (granted) dictation.press() else askMic.launch(Manifest.permission.RECORD_AUDIO)
        return granted
    }
    // Photos from the phone's picker or its camera, shrunk before they are shown.
    var attaching by remember { mutableStateOf(false) }
    fun took(uris: List<Uri>) { attachPhotos?.invoke(uris) }
    val pickPhotos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(4)) { took(it) }
    // Saved: the camera may take the app's place in memory meanwhile.
    var shot by rememberSaveable { mutableStateOf<Uri?>(null) }
    val takePhoto = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        shot?.takeIf { ok }?.let { took(listOf(it)) }
    }
    LaunchedEffect(dictation.problem) {
        if (dictation.problem != null) {
            delay(4000)
            dictation.clearProblem()
        }
    }
    val full = text.isNotBlank() || photos.isNotEmpty()
    // Photo and voice stand on the line while it is empty. With something on it *send* does, and
    // they move up to the headline's end, or to the line over it, so that a photo or more words can
    // still be put in.
    val tools: @Composable () -> Unit = {
        Row {
            if (attachPhotos != null && !answering && !outgoing && !dictation.listening) GlyphButton("photo", "Add a photo", before = 24.dp, after = if (dictation.available) 11.dp else Guide.Right) { attaching = true }
            if (dictation.available && !outgoing) MicButton(dictation.listening, ::micDown, dictation::lift)
        }
    }
    Column(Modifier.navigationBarsPadding().imePadding()) {
        val seconds = heard(dictation.listening)
        val note = when {
            dictation.listening -> "%d:%02d".format(seconds / 60, seconds % 60)
            outgoing -> if (reconnecting) "waiting for the hub" else "sending"
            else -> ""
        }
        val above = full && note.isEmpty()
        if (busy && !waiting && !resuming && v != null) Works(v, if (stoppable) stop else null, full, if (full) tools else null, waits, unanswered)
        else if (!waiting) Box {
            Headline(Pane.Prompt, note = note, edge = true, taken = if (above) 82.dp else 0.dp)
            if (above) Box(Modifier.align(Alignment.TopEnd).padding(top = 5.dp).lineHigh()) { tools() }
        }
        more()
        // What changes what *send* does, or why it did not.
        val (said, color) = when {
            outgoing && reconnecting -> "Sent once the hub is back, or left here after 45 s." to p.textDim
            notSent != null -> notSent to p.bad
            dictation.problem != null -> dictation.problem!! to p.textDim
            resuming -> "This session has ended. A prompt resumes it here." to p.textDim
            !stoppable && !answering -> "Goes in as a message from another session, with no stop from here." to p.textDim
            else -> null to p.textDim
        }
        if (said != null) Lines { Line(Modifier.step(35.dp)) { Words(said, color = color, lines = 3) } }
        // The photos going with it, each with a cross to take it out.
        if (photos.isNotEmpty()) Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.padding(start = Guide.Text, top = 16.dp).horizontalScroll(rememberScrollState()),
        ) {
            for (photo in photos) Row(verticalAlignment = Alignment.CenterVertically) {
                Image(photo.thumb, photo.name, contentScale = ContentScale.Crop, modifier = Modifier.size(96.dp, 60.dp))
                GlyphButton("close", "Take ${photo.name} out", p.textDim, before = 12.dp, after = 12.dp, enabled = !outgoing) { detachPhoto(photo) }
            }
        }
        SlashOver(slash, !waiting, { field = TextFieldValue(it, TextRange(it.length)); onText(it) }) { Column {
        // The line itself.
        val ghost = dictation.partial.takeIf { dictation.listening && it.isNotBlank() }
        // A tap anywhere on it begins to write: the letters themselves are a small thing to hit.
        val focus = remember { FocusRequester() }
        val keyboard = LocalSoftwareKeyboardController.current
        Lines(Modifier.clickable(remember { MutableInteractionSource() }, indication = null) { focus.requestFocus(); keyboard?.show() }, foot = 32.dp) {
            val shown = ghost?.let { Ghost(field.selection.start, it, p.textDim) }
            val suggested = suggestion.takeIf { it.isNotBlank() && !resuming && !answering && !busy && !waiting }
            ButtonLine(
                Modifier.step(if (waiting) 29.dp else 35.dp),
                sign = { if (dictation.listening) GlyphSign("mic", p.placeEdge) else GlyphSign("prompt", p.text) },
                buttons = {
                    if (full && !dictation.listening) {
                        if (busy && !resuming && !answering) GlyphButton("queue", "Queue", p.text, enabled = !outgoing, onClick = sent)
                        else GlyphButton("enter", if (answering) "Answer" else "Send", p.text, enabled = !outgoing, onClick = sent)
                    } else tools()
                },
            ) {
                if (dictation.listening && field.text.isEmpty() && ghost == null) {
                    Voice(dictation.level, Modifier.fillMaxWidth())
                    Words(if (dictation.latched) "listening" else "let go to stop", Modifier.align(Alignment.CenterEnd).background(p.ground).padding(start = 8.dp, end = 4.dp), color = p.textSoft)
                } else Writing(
                    field,
                    // On its way it stays as it is; closed to writing, it would send the keyboard away and call it back.
                    { if (!outgoing) { field = it; if (it.text != text) onText(it.text) } },
                    when {
                        resuming -> "go on with a prompt"
                        answering -> "or your own words"
                        waiting -> "or something else"
                        busy -> "and then?"
                        else -> "what next?"
                    },
                    Modifier.focusRequester(focus).then(if (slash == null) Modifier else Modifier.onFocusChanged { if (it.hasFocus) slash.begins() }.onInterceptKeyBeforeSoftKeyboard { k ->
                        // The menu goes before the keyboard does.
                        (slash.open && k.key == Key.Back).also { if (it && k.type == KeyEventType.KeyUp) slash.shut() }
                    }),
                    // Where a request has lines of its own to write on, the place is there.
                    waits = !waiting || answering,
                    shown = shown ?: VisualTransformation.None,
                    cursorAt = shown?.filter(AnnotatedString(field.text))?.offsetMapping?.originalToTransformed(field.selection.end) ?: field.selection.end,
                    // As Claude Code's terminal offers it: dim, taken whole with a tap.
                    empty = suggested?.let {
                        {
                            Row {
                                Words(it, Modifier.weight(1f, fill = false).alignByBaseline(), color = p.textDim)
                                Words("take", Modifier.padding(start = 17.dp).alignByBaseline().press("Take the suggestion") {
                                    field = TextFieldValue(it, TextRange(it.length))
                                    onText(it)
                                }, color = p.textSoft)
                            }
                        }
                    },
                ).also { slash?.hint?.takeIf { it.first == field.text }?.let { (name, what) ->
                    // Behind the cursor, which has the cell after the name. That is as wide as it is drawn: not each letter of every script has a cell.
                    val wide = rememberTextMeasurer().measure(name, Type.Text, softWrap = false).size.width
                    Words(what, Modifier.padding(start = with(LocalDensity.current) { wide.toDp() + LETTER.sp.toDp() } + 4.dp), color = p.textDim)
                } }
            }
        }
        if (controls) Controls(mode, pickMode, modeChanged, modelInUse?.takeIf { it.label.isNotEmpty() }, pickModel, modelChanged)
        } }
    }
    if (attaching) Sheet({ attaching = false }) {
        Spacer(Modifier.height(20.dp))
        Act("from the phone's photos", icon = "photo") {
            attaching = false
            pickPhotos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        }
        Act("with the camera", icon = "photo") {
            attaching = false
            val uri = cameraFile(context)
            shot = uri
            takePhoto.launch(uri)
        }
        Spacer(Modifier.height(20.dp))
    }
}

/** How wide a letter is. */
private const val LETTER = 8.4f

/** How many seconds it has listened. */
@Composable
private fun heard(listening: Boolean): Int {
    var seconds by remember(listening) { mutableIntStateOf(0) }
    LaunchedEffect(listening) { while (listening) { delay(1000); seconds++ } }
    return seconds
}

/** While an agent works: how long since the prompt that began it and the tokens it has written
 *  (phase item 30), from the turn and not from when this was drawn; the turning wheel, what it
 *  does, or that its model does not answer, and *stop*, with [tools] before it. */
@Composable
private fun Works(v: OpenSession, stop: (() -> Unit)?, then: Boolean, tools: (@Composable () -> Unit)?, waits: String?, unanswered: Unanswered?) {
    val p = paint
    var progress by remember { mutableStateOf(v.working()) }
    var now by remember { mutableStateOf(System.currentTimeMillis()) }
    LaunchedEffect(v) {
        while (true) {
            // Not in the middle of a movement.
            Stir.still()
            progress = v.working()
            now = System.currentTimeMillis()
            delay(1000)
        }
    }
    val narrow = LocalNarrow.current
    val note = progress?.let { w ->
        listOfNotNull(w.outputTokens?.takeIf { it > 0uL && !narrow }?.let { "${thousands(it)} tokens" }, elapsed((now - w.sinceMs).coerceAtLeast(0L).toULong())).joinToString(", ")
    }.orEmpty()
    // The call that is still open is what it does; between calls it thinks.
    val does = remember(v.version) { v.view.doing()?.let { said(it) } ?: "thinking" }
    val doing = unanswered?.let { unansweredSays(it, now) } ?: does
    Headline(if (waits == null) Pane.Working else Pane.Waits, note = note, edge = true)
    if (waits != null) {
        Lines(hang = true, foot = 13.dp) {
            ButtonLine(
                Modifier.step(35.dp),
                sign = { SignMark(Sign.Waits) },
                buttons = { Row { tools?.invoke(); if (stop != null) GlyphButton("stop", if (then) "Interrupt, then send" else "Interrupt", p.text, onClick = stop) } },
            ) { Words(if (waits.isEmpty()) "others are answered first; this one goes on by itself" else "other sessions of $waits are answered first; this one goes on by itself", color = p.textSoft, lines = 4) }
        }
        return
    }
    // A tap shows a long command whole: while it runs it stands nowhere else.
    var whole by remember(does) { mutableStateOf(false) }
    // Over the prompt's line, which *stop* reaches into.
    Lines(Modifier.zIndex(1f).press(if (whole) "Show its first line" else "Show it whole") { whole = !whole }) {
        ButtonLine(
            Modifier.step(35.dp),
            sign = { SignMark(Sign.Works) },
            buttons = {
                Row {
                    tools?.invoke()
                    if (stop != null) GlyphButton("stop", if (then) "Interrupt, then send" else "Interrupt", p.text, onClick = stop)
                }
            },
        ) { Words(doing, color = p.textSoft, lines = if (whole) 8 else if (unanswered != null) 3 else 1) }
    }
}

/** The microphone: tapped, it listens until the next tap; held, until let go (ADR-0074). While it
 *  listens it is *stop*. [down] says whether listening started; [up] gets how long it was held,
 *  the press taken by a scroll counting as let go. */
@Composable
private fun MicButton(listening: Boolean, down: () -> Boolean, up: (Long) -> Unit) {
    val haptics = LocalHapticFeedback.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .height(48.dp)
            .semantics { contentDescription = if (listening) "Stop dictating" else "Dictate: tap, or hold" }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val start = awaitFirstDown().also { it.consume() }.uptimeMillis
                    if (down()) haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    // Up, or cancelled: either ends the press.
                    var last = start
                    do {
                        val event = awaitPointerEvent()
                        event.changes.forEach { it.consume(); last = it.uptimeMillis }
                    } while (event.changes.any { it.pressed })
                    up(last - start)
                }
            }
            .padding(start = 12.dp, end = Guide.Right),
    ) { if (listening) Glyph("stop", paint.text) else Glyph("mic") }
}

/** What is heard, as fine lines as high as the voice was loud, the latest at the right. */
@Composable
private fun Voice(level: Float, modifier: Modifier = Modifier) {
    val color = paint.textSoft
    val loud = remember { mutableStateListOf<Float>() }
    LaunchedEffect(level) { loud += level; if (loud.size > 90) loud.removeAt(0) }
    Canvas(modifier.padding(start = Guide.Bearing).height(20.dp)) {
        val pitch = 4.2.dp.toPx()
        val n = (size.width / pitch).toInt()
        for (i in 0 until n) {
            val high = maxOf(1.2.dp.toPx(), loud.getOrElse(loud.size - n + i) { 0f } * size.height / 2)
            drawLine(color, Offset(i * pitch, center.y - high), Offset(i * pitch, center.y + high), 1.8.dp.toPx())
        }
    }
}

/** The words being dictated, shown faint at the cursor (`at`) inside the prompt's text and
 *  not part of it; the cursor stands after them. */
private class Ghost(private val at: Int, private val words: String, private val color: Color) : VisualTransformation {
    override fun filter(text: AnnotatedString): TransformedText {
        val i = at.coerceIn(0, text.length)
        val ghost = (if (i > 0 && !text[i - 1].isWhitespace()) " " else "") + words
        val n = ghost.length
        val shown = buildAnnotatedString {
            append(text.subSequence(0, i))
            withStyle(SpanStyle(color = color)) { append(ghost) }
            append(text.subSequence(i, text.length))
        }
        return TransformedText(shown, object : OffsetMapping {
            override fun originalToTransformed(offset: Int) = if (offset < i) offset else offset + n
            override fun transformedToOriginal(offset: Int) = when {
                offset <= i -> offset
                offset <= i + n -> i
                else -> offset - n
            }
        })
    }
}

/** A prompt the node holds until the turn ends: *now* hands it to Claude, which takes it
 *  at its next step; the cross drops it. */
@Composable
internal fun QueuedLine(q: QueuedPrompt, sendNow: () -> Unit, discard: () -> Unit) = Lines {
    val view = LocalView.current
    ButtonLine(
        Modifier.step(35.dp),
        sign = { Box(Modifier.semantics { contentDescription = "Queued" }) { GlyphSign("queue", paint.textDim) } },
        buttons = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Quiet("now", "Send it now", Modifier.padding(vertical = 14.dp, horizontal = 12.dp)) { view.tick(); sendNow() }
                GlyphButton("close", "Drop it", paint.textDim, before = 4.dp, onClick = discard)
            }
        },
    ) { Words(q.text, color = paint.textSoft, lines = 2) }
}

/** The mode as a running session has it: started to ask, it may still say Claude Code's launch name. */
internal fun modeOf(s: SessionInfo): String = if (s.permissionMode == "manual") "default" else s.permissionMode

/** How a permission mode is drawn: the prompt's chevron with what holds it back. */
internal fun modeIcon(mode: String): String = when (mode) {
    "plan" -> "plan"
    "acceptEdits" -> "edits"
    "auto" -> "auto"
    "bypassPermissions" -> "bypass"
    "default" -> "ask"
    else -> "unsaid"
}

/** Under the line: how freely it goes at the left, which model and how hard it thinks at the
 *  right. Each half is a target 48 high that opens its sheet; what was changed is bright until a
 *  reply has taken it. */
@Composable
internal fun Controls(mode: String, pickMode: (() -> Unit)?, modeChanged: Boolean, model: ModelInUse?, pickModel: (() -> Unit)?, modelChanged: Boolean) = FootLine {
    val p = paint
    Column {
        Hairline()
        Row(Modifier.height(48.dp * grown).then(LocalFoot.current)) {
            Box(Modifier.fillMaxHeight().weight(1f).press(if (pickMode != null) "Change it" else null, enabled = pickMode != null) { pickMode?.invoke() }) {
                // Its place is never empty: a session says its mode with its first prompt, not before.
                val c = if (modeChanged) p.text else if (mode.isEmpty()) p.textDim else p.textSoft
                val said = modeWord(mode).ifEmpty { "not known yet" }
                Lines(Modifier.semantics(mergeDescendants = true) { contentDescription = "Permission mode: $said" }) {
                    ButtonLine(Modifier.step(27.dp), sign = { GlyphSign(modeIcon(mode), c) }, buttons = {}) { Words(said, color = c, strong = modeChanged) }
                }
            }
            val level = EFFORTS.indexOf(model?.effort)
            val c = if (modelChanged) p.text else p.textSoft
            Box(
                Modifier.fillMaxHeight().press(if (pickModel != null) "Change it" else null, enabled = pickModel != null) { pickModel?.invoke() }
                    .semantics(mergeDescendants = true) { contentDescription = "Model: " + (model?.let { m -> listOf(m.label, effortLabel(m.effort)).filter { it.isNotEmpty() }.joinToString(", ") } ?: "the account's") },
            ) {
                if (model != null || pickModel != null) Lines(Modifier.width(androidx.compose.foundation.layout.IntrinsicSize.Max)) {
                    Row(Modifier.step(27.dp).padding(start = 16.dp, end = Guide.Right)) {
                        Glyph("model", c, Modifier.beside().alignByBaseline())
                        Words(model?.label?.substringAfterLast('/')?.lowercase()?.replace(' ', '-') ?: "model", Modifier.padding(start = 8.dp).alignByBaseline(), color = c, strong = modelChanged)
                        if (level >= 0) Effort(level, c, Modifier.padding(start = 8.dp).beside().alignByBaseline())
                    }
                }
            }
        }
    }
}

/** An effort level as people say it: "Extra high" for `xhigh`. */
internal fun effortLabel(e: String): String = if (e == "xhigh") "Extra high" else e.replaceFirstChar { it.uppercase() }

private val EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

/** The modes there are, and what each means. */
private val MODES = listOf(
    "plan" to "reads and plans, changes nothing",
    "default" to "asks before each change",
    "acceptEdits" to "edits go ahead, the rest asks",
    "auto" to "the agent decides what is safe",
    "bypassPermissions" to "every tool runs without asking",
)

/** Picks the permission mode: a tap switches it. Those a session [can] be switched to (`Caps.modes`; to bypass
 *  one can only be started, EXP-20261209-m72qhj), or any for one that is only begun. */
@Composable
internal fun ModeSheet(now: String, can: (String) -> Boolean = { true }, up: () -> Boolean = { true }, dismiss: () -> Unit, pick: (String) -> Unit) = Sheet(dismiss, up) {
    val p = paint
    Headline(Pane.Mode, Modifier.padding(top = 34.dp, bottom = 16.dp))
    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) { for ((mode, what) in MODES) {
        val on = mode == now
        if (!on && !can(mode)) continue
        Piece { Lines(Modifier.press("Switch to it", enabled = !on) { dismiss(); pick(mode) }, foot = 17.dp, hang = true) {
            val c = if (on) p.text else p.textSoft
            Line(Modifier.step(23.dp), sign = { GlyphSign(modeIcon(mode), c) }, end = if (on) ({ SignMark(Sign.Here, Modifier.beside(), back = true) }) else null) {
                Words(modeWord(mode), color = c, strong = on)
            }
            Line(Modifier.step(20.dp)) { Words(what, color = p.textDim) }
        } }
    } }
    Spacer(Modifier.height(16.dp))
}

/** How the core marks an alias, which always names a line's newest. */
internal const val LATEST = " (latest)"

/** Picks a model, for a start or for a session, and for the session an effort: a tap switches it, from the next reply on. The
 *  lines are what the hub has for this machine, agent and account ([ModelList]), then the default; the efforts those the
 *  model takes. Where there is no list one writes the model, under why there is none. The efforts, and what is left to think
 *  with, stand still at the foot. */
@Composable
internal fun ModelSheet(now: ModelInUse?, list: ModelList, account: ClaudeTokenInfo?, start: Boolean = false, up: () -> Boolean = { true }, dismiss: () -> Unit, pick: (String, String) -> Unit) = Sheet(dismiss, up) {
    val p = paint
    val usual = list.choices.firstOrNull()
    val rows = list.choices.drop(1) + listOfNotNull(usual?.copy(value = if (start) "" else "default"))
    // What runs now: its model's line ("Opus 5.6"), else its alias.
    val nowLabel = now?.label.orEmpty()
    val nowValue = rows.firstOrNull { nowLabel.isNotEmpty() && (it.label == nowLabel || it.value == nowLabel) }?.value
        ?: nowLabel.substringBefore(' ').lowercase().takeIf { a -> rows.any { it.value == a } } ?: if (start && nowLabel.isEmpty()) "" else null
    // Another agent names its models by who has them: a name so long has a line of its own.
    val long = rows.any { it.detail.length > 24 && '/' in it.detail }
    // The models scroll, and the effort stands at the foot, so that a long list hides neither that there is one nor which.
    val scroll = rememberScrollState()
    val row = with(LocalDensity.current) { (if (long) 56 else 48).dp.toPx() * grown }
    WhileShown { scroll.scrollTo(((rows.indexOfFirst { it.value == nowValue } - 1) * row).roundToInt().coerceAtLeast(0)) }
    Headline(Pane.Model, Modifier.padding(top = 34.dp, bottom = 10.dp))
    Column(Modifier.weight(1f, fill = false).verticalScroll(scroll)) {
        for (c in rows) {
            val on = c.value == nowValue
            val detail = listOf(if (c.label.endsWith(LATEST)) "latest" else "", if (enlarged && !long) "" else c.detail).filter { it.isNotEmpty() }.joinToString(", ")
            Piece { Lines(Modifier.press("Switch to it", enabled = !on) { pick(c.value, "") }, foot = if (long) 13.dp else 19.dp, hang = true) {
                Line(Modifier.step(if (long) 23.dp else 29.dp), sign = if (on) ({ SignMark(Sign.Here) }) else null, end = { if (!long) Words(detail, Modifier.widthIn(max = LocalPage.current * 0.38f), color = p.textDim) }) {
                    Words(c.label.removeSuffix(LATEST), color = if (on) p.text else p.textSoft, strong = on)
                }
                if (long) Line(Modifier.step(20.dp)) { Words(detail, color = p.textDim, lines = 2) }
            } }
        }
    }
    if (list.unlisted.isNotEmpty()) {
        var written by remember { mutableStateOf(TextFieldValue()) }
        Lines(Modifier.imePadding(), foot = 11.dp, hang = true) {
            Line(Modifier.step(28.dp)) { Words(list.unlisted, color = p.textSoft, lines = 4) }
            ButtonLine(Modifier.step(33.dp), sign = { GlyphSign("prompt", p.text) }, buttons = {
                GlyphButton("enter", "Take this one", p.text, enabled = written.text.isNotBlank()) { pick(written.text.trim(), "") }
            }) { Writing(written, { written = it.copy(text = it.text.replace("\n", "")) }, "the model, as it is called there", waits = false) }
        }
    }
    val efforts = rows.firstOrNull { it.value == nowValue }?.efforts ?: usual?.efforts.orEmpty()
    if (!start && usual != null) {
        val chosen = efforts.indexOf(now?.effort.orEmpty())
        Headline(Pane.Effort, Modifier.padding(top = 16.dp), note = now?.effort.orEmpty().takeIf { chosen >= 0 }.orEmpty())
        // As high without an effort as with one: nothing moves as another model is picked.
        Row(Modifier.fillMaxWidth().height(60.dp + 28.dp * grown).padding(start = Guide.Margin, end = Guide.Right, top = 15.dp), horizontalArrangement = Arrangement.spacedBy(if (enlarged) 0.dp else 8.dp)) {
            if (efforts.isEmpty()) Words("This model takes no effort.", Modifier.align(Alignment.CenterVertically), color = p.textDim)
            efforts.forEachIndexed { i, e ->
                Column(Modifier.weight(1f).press("Switch to it") { pick("", e) }, horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.height(44.dp), contentAlignment = Alignment.BottomCenter) {
                        Box(Modifier.fillMaxWidth().padding(horizontal = if (enlarged) 1.dp else 0.dp).height((8 + 7 * i.coerceAtMost(5)).dp).background(if (i == chosen) p.textSoft else if (i < chosen) p.ruleStrong else p.rule))
                    }
                    Words(when (e) { "medium" -> "med"; "minimal" -> "min"; else -> e }, Modifier.padding(top = 9.dp), color = if (i == chosen) p.text else p.textDim, strong = i == chosen)
                }
            }
        }
    }
    val used = account?.fiveHourPct
    // What is left to think with is on the accounts' page too: with little height it leaves the room to the models.
    if (account != null && used != null && !low()) {
        Headline(Pane.Window, Modifier.padding(top = 23.dp), note = account.name)
        Lines(foot = 11.dp) {
            Line(Modifier.step(35.dp), broad = true, sign = { Dial((used / 100).toFloat(), 32.dp) }, end = account.fiveHourResetsS?.let { { Words("back " + backIn(it), color = p.textDim) } }) {
                Row {
                    Words("${used.roundToInt()}%", strong = true)
                    Words(" used", color = p.textDim)
                }
            }
        }
    }
    Spacer(Modifier.height(12.dp))
}

/** "in 2h 09m". */
private fun backIn(resetsS: Long): String {
    val minutes = ((resetsS * 1000 - System.currentTimeMillis()) / 60_000).coerceAtLeast(0)
    return if (minutes < 60) "in ${minutes}m" else "in ${minutes / 60}h ${"%02d".format(minutes % 60)}m"
}
