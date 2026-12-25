package me.leoank.saarthi

import android.Manifest
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AddPhotoAlternate
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicNone
import androidx.compose.material.icons.filled.PhotoCamera
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.saarthi_core.ModelChoice
import uniffi.saarthi_core.ModelInUse
import uniffi.saarthi_core.QueuedPrompt
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.Row

/** The prompt box (ADR-0072): the session's state on a line of its own above it, then a
 *  box with `❯` and the text, and under a dashed rule its tools: the model chip, stop and
 *  send on the right. Nothing sits over the state line, so it reads in full. */
@Composable
internal fun PromptBar(
    text: String,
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
    /** Claude Code's suggested next prompt (EXP-20261209-krtvaq), shown dim in the empty bar
     *  with a chip that takes it; empty when there is none. */
    suggestion: String = "",
    /** The permission mode in force, and how to switch it; null where it cannot be. */
    mode: String = "",
    pickMode: ((String) -> Unit)? = null,
    /** Photos in the prompt (ADR-0071), and how more are added and one taken out; null
     *  where a prompt takes none. */
    photos: List<Attached> = emptyList(),
    attachPhotos: ((List<Attached>) -> Unit)? = null,
    detachPhoto: (Attached) -> Unit = {},
    send: () -> Unit,
    stop: () -> Unit,
) {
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
    val scope = rememberCoroutineScope()
    var attachMenu by remember { mutableStateOf(false) }
    fun took(uris: List<Uri>) {
        val add = attachPhotos ?: return
        scope.launch { add(uris.mapNotNull { attach(context, it) }) }
    }
    val pickPhotos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(4)) { took(it) }
    var shot by remember { mutableStateOf<Uri?>(null) }
    val takePhoto = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok ->
        shot?.takeIf { ok }?.let { took(listOf(it)) }
    }
    LaunchedEffect(dictation.problem) {
        if (dictation.problem != null) {
            delay(4000)
            dictation.clearProblem()
        }
    }
    Column(Modifier.navigationBarsPadding().imePadding().padding(horizontal = 12.dp, vertical = 8.dp)) {
        // One line on the session's state, where it changes what Send does.
        val (state, tint) = when {
            outgoing && reconnecting -> "Waiting for the hub · sent once it is back, or left here after 45 s" to MaterialTheme.colorScheme.onSurfaceVariant
            outgoing -> "Sending…" to MaterialTheme.colorScheme.onSurfaceVariant
            notSent != null -> notSent to MaterialTheme.colorScheme.error
            resuming -> "Ended · Send resumes it headless on its node, in place" to MaterialTheme.colorScheme.onSurfaceVariant
            answering -> "Claude asks · tap an option, or type its number or your own answer" to MaterialTheme.colorScheme.tertiary
            waiting -> "Waiting for you · answer the card above" to MaterialTheme.colorScheme.tertiary
            !stoppable -> "Started outside saarthi run · Claude sees this as a message from another session · no stop from here" to MaterialTheme.colorScheme.onSurfaceVariant
            busy -> "Claude is working · Send queues it for when this turn ends · ■ interrupts" to MaterialTheme.colorScheme.onSurfaceVariant
            else -> null to MaterialTheme.colorScheme.onSurfaceVariant
        }
        state?.let {
            Text(
                it,
                style = MaterialTheme.typography.labelSmall,
                color = tint,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, bottom = 6.dp),
            )
        }
        Column(
            Modifier
                .fillMaxWidth()
                .background(Flame.S0, RoundedCornerShape(6.dp))
                .border(1.dp, Flame.LineStrong, RoundedCornerShape(6.dp)),
        ) {
            // A shell's prompt (ADR-0069), and the text after it.
            Row(Modifier.padding(start = 12.dp, end = 12.dp, top = 4.dp)) {
                Text(
                    "❯",
                    fontFamily = Mono,
                    fontWeight = FontWeight.Bold,
                    color = Flame.Blue,
                    style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.padding(top = 8.dp, end = 10.dp),
                )
                // The words being heard, faint at the cursor until they are put in.
                val ghost = dictation.partial.takeIf { dictation.listening && it.isNotBlank() }
                val ghostColor = Flame.Dim
                BasicTextField(
                    value = field,
                    onValueChange = { field = it; if (it.text != text) onText(it.text) },
                    readOnly = outgoing,
                    visualTransformation = ghost?.let { Ghost(field.selection.start, it, ghostColor) } ?: VisualTransformation.None,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    maxLines = 6,
                    modifier = Modifier.weight(1f),
                    decorationBox = { inner ->
                        Box(Modifier.heightIn(min = 40.dp).padding(vertical = 8.dp)) {
                            val suggested = suggestion.takeIf { it.isNotBlank() && !resuming && !answering && !busy }
                            if (field.text.isEmpty() && ghost == null && suggested != null) {
                                // As Claude Code's terminal offers it: dim, taken whole with a tap.
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(
                                        suggested,
                                        style = MaterialTheme.typography.bodyLarge,
                                        fontStyle = FontStyle.Italic,
                                        color = Flame.Dim,
                                        maxLines = 2,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f, fill = false),
                                    )
                                    Spacer(Modifier.width(8.dp))
                                    Text(
                                        "take ⇥",
                                        fontFamily = Mono,
                                        fontSize = 11.sp,
                                        color = Flame.Soft,
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(4.dp))
                                            .border(1.dp, Flame.LineStrong, RoundedCornerShape(4.dp))
                                            .clickable {
                                                field = TextFieldValue(suggested, TextRange(suggested.length))
                                                onText(suggested)
                                            }
                                            .padding(horizontal = 6.dp, vertical = 2.dp),
                                    )
                                }
                            } else if (field.text.isEmpty() && ghost == null) {
                                Text(
                                    when {
                                        resuming -> "Resume with a prompt"
                                        answering -> "An option's number, or your answer"
                                        busy -> "Queue a prompt"
                                        else -> "Prompt Claude"
                                    },
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            inner()
                        }
                    },
                )
            }
            // The photos going with it, each with a cross to take it out.
            if (photos.isNotEmpty()) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, bottom = 8.dp),
                ) {
                    for (p in photos) {
                        Box {
                            Image(
                                p.thumb,
                                p.name,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.size(56.dp).clip(RoundedCornerShape(4.dp)).border(1.dp, Flame.LineStrong, RoundedCornerShape(4.dp)),
                            )
                            Box(
                                contentAlignment = Alignment.Center,
                                modifier = Modifier
                                    .align(Alignment.TopEnd)
                                    .padding(2.dp)
                                    .size(20.dp)
                                    .clip(RoundedCornerShape(50))
                                    .background(Flame.Bg.copy(alpha = 0.8f))
                                    .clickable(enabled = !outgoing) { detachPhoto(p) },
                            ) {
                                Icon(Icons.Filled.Close, "Take ${p.name} out", tint = Flame.Text, modifier = Modifier.size(13.dp))
                            }
                        }
                    }
                }
            }
            // The tools, under a dashed rule.
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth().dashedTop().padding(start = 6.dp, end = 6.dp, top = 5.dp, bottom = 5.dp),
            ) {
                if (attachPhotos != null && !outgoing) {
                    Box {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .size(ROUND_BUTTON)
                                .clip(TOOL_SHAPE)
                                .background(Flame.S2)
                                .border(1.dp, Flame.LineStrong, TOOL_SHAPE)
                                .clickable(role = androidx.compose.ui.semantics.Role.Button) { attachMenu = true },
                        ) {
                            Icon(Icons.Filled.AddPhotoAlternate, "Add a photo", tint = Flame.Soft, modifier = Modifier.size(20.dp))
                        }
                        DropdownMenu(attachMenu, onDismissRequest = { attachMenu = false }, containerColor = Flame.S1) {
                            DropdownMenuItem(
                                text = { Text("Photos", fontFamily = Mono) },
                                leadingIcon = { Icon(Icons.Filled.PhotoLibrary, null) },
                                onClick = {
                                    attachMenu = false
                                    pickPhotos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Camera", fontFamily = Mono) },
                                leadingIcon = { Icon(Icons.Filled.PhotoCamera, null) },
                                onClick = {
                                    attachMenu = false
                                    val uri = cameraFile(context)
                                    shot = uri
                                    takePhoto.launch(uri)
                                },
                            )
                        }
                    }
                    Spacer(Modifier.width(6.dp))
                }
                if (dictation.available && !outgoing) {
                    MicButton(dictation.listening, dictation.level, ::micDown, dictation::lift)
                    Spacer(Modifier.width(8.dp))
                }
                // While listening, how it ends; after a try that gave nothing, why. The words
                // themselves show in the prompt.
                val heard = when {
                    dictation.listening && dictation.latched -> "tap to stop"
                    dictation.listening -> "let go to stop"
                    else -> dictation.problem
                }
                Box(Modifier.weight(1f)) {
                    heard?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            fontStyle = FontStyle.Italic,
                            color = if (dictation.listening) Flame.Soft else Flame.Dim,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(end = 8.dp),
                        )
                    }
                }
                // Only while Claude works: idle, there is nothing to stop.
                if (stoppable && busy && !resuming) {
                    RoundButton(
                        onClick = stop,
                        enabled = true,
                        container = MaterialTheme.colorScheme.error,
                        content = MaterialTheme.colorScheme.onError,
                    ) {
                        Icon(Icons.Filled.Stop, if (text.isBlank()) "Interrupt" else "Interrupt, then send", Modifier.size(18.dp))
                    }
                    Spacer(Modifier.width(8.dp))
                }
                RoundButton(
                    onClick = send,
                    enabled = (text.isNotBlank() || photos.isNotEmpty()) && !outgoing,
                    container = MaterialTheme.colorScheme.primary,
                    content = MaterialTheme.colorScheme.onPrimary,
                ) {
                    if (busy && !resuming) Icon(Icons.Filled.Schedule, "Queue", Modifier.size(20.dp))
                    else Icon(Icons.Filled.ArrowUpward, "Send", Modifier.size(20.dp))
                }
            }
        }
        // The mode and the model on a line under the box, as Claude Code says its mode under
        // its prompt: on the tools' row they crowded out the stop button.
        val model = modelInUse?.takeIf { it.label.isNotEmpty() }
        if (mode.isNotEmpty() || model != null) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth().padding(start = 4.dp, top = 2.dp),
            ) {
                if (mode.isNotEmpty()) ModeChip(mode, pickMode)
                if (mode.isNotEmpty() && model != null) Text("·", fontFamily = Mono, fontSize = 12.sp, color = Flame.Dim, modifier = Modifier.padding(horizontal = 2.dp))
                model?.let { ModelChip(it, pickModel) }
            }
        }
    }
}

private val ROUND_BUTTON = 36.dp
/** Every key on the prompt's tools row: one corner, one height. */
private val TOOL_SHAPE = RoundedCornerShape(6.dp)
/** The status line under the prompt box: tall enough to tap, no taller. */
private val STATUS_HEIGHT = 28.dp

/** The mic, a wide key: tapped, it listens until the next tap; held, until let go (ADR-0074).
 *  Dim at rest; listening, amber, with a ring that swells with the voice. [down] says whether
 *  listening started; [up] gets how long it was held, the press taken by a scroll counting
 *  as let go. */
@Composable
private fun MicButton(listening: Boolean, level: Float, down: () -> Boolean, up: (Long) -> Unit) {
    val haptics = LocalHapticFeedback.current
    val shape = TOOL_SHAPE
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .width(52.dp)
            .height(ROUND_BUTTON)
            .clip(shape)
            .background(if (listening) Flame.soft(Flame.Hot, 0.14f) else Flame.S2)
            .border(1.dp, if (listening) Flame.soft(Flame.Hot, 0.6f) else Flame.LineStrong, shape)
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
            },
    ) {
        if (listening) {
            Box(
                Modifier
                    .size(20.dp + 14.dp * level)
                    .border(1.5.dp, Flame.soft(Flame.Hot, 0.35f + 0.5f * level), RoundedCornerShape(50)),
            )
        }
        Icon(
            if (listening) Icons.Filled.Mic else Icons.Filled.MicNone,
            null,
            tint = if (listening) Flame.Hot else Flame.Text,
            modifier = Modifier.size(22.dp),
        )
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
            withStyle(SpanStyle(color = color, fontStyle = FontStyle.Italic)) { append(ghost) }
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

/** A prompt the node holds until the turn ends: *Send now* hands it to Claude, which takes it
 *  at its next step; the cross drops it. */
@Composable
internal fun QueuedBubble(q: QueuedPrompt, sendNow: () -> Unit, discard: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 3.dp)
            .background(MaterialTheme.colorScheme.surfaceContainer, RoundedCornerShape(6.dp))
            .padding(start = 14.dp, end = 2.dp),
    ) {
        Icon(Icons.Filled.Schedule, "Queued", Modifier.size(14.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(
            q.text,
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).padding(horizontal = 10.dp, vertical = 8.dp),
        )
        TextButton(onClick = sendNow) { Text("Send now") }
        IconButton(onClick = discard) { Icon(Icons.Filled.Close, "Discard", Modifier.size(18.dp)) }
    }
}

/** A round button whose icon sits at its exact centre; dimmed while disabled. */
@Composable
private fun RoundButton(
    onClick: () -> Unit,
    enabled: Boolean,
    container: Color,
    content: Color,
    icon: @Composable () -> Unit,
) {
    val bg = if (enabled) container else MaterialTheme.colorScheme.surfaceContainerHigh
    val fg = if (enabled) content else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.6f)
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .size(ROUND_BUTTON)
            .clip(TOOL_SHAPE)
            .background(bg)
            .clickable(enabled = enabled, role = androidx.compose.ui.semantics.Role.Button, onClick = onClick),
    ) {
        CompositionLocalProvider(LocalContentColor provides fg) { icon() }
    }
}

/** The modes a session can be switched to, in Claude Code's Shift+Tab order; bypass only for
 *  a session started in it (EXP-20261209-m72qhj). */
private val switchModes = listOf("acceptEdits", "plan", "auto", "default")

/** The permission mode as Claude Code's terminal says it under its prompt, `⏵⏵ accept edits`;
 *  a tap offers the others where the node can switch it (phase PHS-20261209-gmam6v item 18). */
@Composable
private fun ModeChip(mode: String, pick: ((String) -> Unit)?) {
    var open by remember { mutableStateOf(false) }
    Box {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .clip(RoundedCornerShape(4.dp))
                .clickable(enabled = pick != null) { open = true }
                .semantics { contentDescription = "Permission mode: ${modeLabel(mode)}" }
                .heightIn(min = STATUS_HEIGHT)
                .padding(horizontal = 6.dp),
        ) {
            Text(modeMark(mode), fontFamily = Mono, fontSize = 12.sp, color = Flame.Core)
            Spacer(Modifier.width(5.dp))
            Text(modeLabel(mode), fontFamily = Mono, fontSize = 12.sp, color = Flame.Soft)
            if (pick != null) Text(" ▾", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (m in switchModes) {
                DropdownMenuItem(
                    text = { Text("${modeMark(m).padEnd(2)}  ${modeLabel(m)}", fontFamily = Mono, fontSize = 13.sp) },
                    enabled = m != mode,
                    onClick = {
                        open = false
                        pick?.invoke(m)
                    },
                )
            }
        }
    }
}

/** The session's model and effort as a terminal would put them, `◇ opus-5.5 ▁▃▅▆█` (◇, as JetBrains Mono has no ◢): the
 *  model's name and the effort as five bars lit to its level (ADR-0069); a tap offers to
 *  switch them when the node can (phase PHS-20261117-f22kxe item 18). */
@Composable
private fun ModelChip(m: ModelInUse, pick: (() -> Unit)?) {
    val level = EFFORTS.indexOf(m.effort) + 1
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .clip(RoundedCornerShape(4.dp))
            .clickable(enabled = pick != null) { pick?.invoke() }
            .semantics { contentDescription = listOf(m.label, effortLabel(m.effort)).filter { it.isNotEmpty() }.joinToString(", ") }
            .heightIn(min = STATUS_HEIGHT)
            .padding(horizontal = 6.dp),
    ) {
        Text("◇", fontFamily = Mono, fontSize = 11.sp, color = Flame.Core)
        Spacer(Modifier.width(5.dp))
        Text(m.label.lowercase().replace(' ', '-'), fontFamily = Mono, fontSize = 12.sp, color = Flame.Soft, maxLines = 1)
        if (level > 0) {
            Spacer(Modifier.width(6.dp))
            EffortBars(level, height = 9.dp)
        }
        if (pick != null) Text(" ▾", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
    }
}

/** Five bars rising left to right, lit up to `level` in the flame's core. */
@Composable
private fun EffortBars(level: Int, height: androidx.compose.ui.unit.Dp) {
    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(1.5.dp), modifier = Modifier.height(height)) {
        for (i in 1..EFFORTS.size) {
            Box(
                Modifier
                    .width(3.dp)
                    .fillMaxHeight(i / EFFORTS.size.toFloat())
                    .background(if (i <= level) Flame.Core else Flame.LineStrong, RoundedCornerShape(1.dp)),
            )
        }
    }
}

/** An effort level as people say it: "Extra high" for `xhigh`. */
internal fun effortLabel(e: String): String = if (e == "xhigh") "Extra high" else e.replaceFirstChar { it.uppercase() }

private val EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

/** Picks a model and an effort for the session, as a sheet that echoes the commands it will
 *  send (ADR-0069); what is not changed is left as it is. The models are the aliases and the
 *  session's account's list ([choices], ADR-0093), then Claude Code's default; the efforts
 *  those the model takes. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ModelPicker(now: ModelInUse?, choices: List<ModelChoice>, dismiss: () -> Unit, pick: (String, String) -> Unit) {
    var model by remember { mutableStateOf("") }
    var effort by remember { mutableStateOf("") }
    val rows = choices.drop(1) + ModelChoice("default", "Default", "what the account picks", EFFORTS)
    // What runs now: its model's line ("Opus 5.6"), else its alias.
    val nowLabel = now?.label.orEmpty()
    val nowValue = rows.firstOrNull { it.label == nowLabel }?.value
        ?: nowLabel.substringBefore(' ').lowercase().takeIf { a -> rows.any { it.value == a } }.orEmpty()
    val efforts = rows.firstOrNull { it.value == model.ifEmpty { nowValue } }?.efforts ?: EFFORTS
    // Fully open: half-open, its buttons would sit below the screen's edge.
    ModalBottomSheet(
        onDismissRequest = dismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Flame.S0,
        shape = RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp),
    ) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 20.dp)) {
            @Composable
            fun rule(name: String) = Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 14.dp, bottom = 8.dp)) {
                Text("── ", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
                Text(name, fontFamily = Mono, fontSize = 11.sp, fontWeight = FontWeight.SemiBold, color = Flame.Text)
                Spacer(Modifier.width(8.dp))
                Box(Modifier.weight(1f).height(1.dp).background(Flame.Line))
            }
            rule("model and effort")
            // What the switch will send, or what runs now.
            val echo = listOfNotNull(
                model.ifEmpty { null }?.let { "/model $it" },
                effort.ifEmpty { null }?.let { "/effort $it" },
            )
            Row {
                Text("❯ ", fontFamily = Mono, fontSize = 12.sp, color = Flame.Blue, fontWeight = FontWeight.Bold)
                Text(
                    if (echo.isEmpty()) now?.let { listOf(it.label.lowercase().replace(' ', '-'), it.effort).filter { v -> v.isNotEmpty() }.joinToString(" · ") }.orEmpty()
                    else echo.joinToString(" · "),
                    fontFamily = Mono, fontSize = 12.sp, color = Flame.Soft,
                )
                Text(if (echo.isEmpty()) "  # now" else "", fontFamily = Mono, fontSize = 12.sp, color = Flame.Dim)
            }
            Spacer(Modifier.height(10.dp))
            for (c in rows) {
                val (value, name, what) = Triple(c.value, c.label, c.detail)
                val on = model == value || model.isEmpty() && value == nowValue
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(4.dp))
                        .then(if (on) Modifier.background(Flame.soft(Flame.Blue, 0.12f)).border(1.dp, Flame.soft(Flame.Blue, 0.5f), RoundedCornerShape(4.dp)) else Modifier)
                        .clickable {
                            model = if (model == value) "" else value
                            // an effort the new model does not take is dropped
                            val takes = rows.firstOrNull { it.value == model.ifEmpty { nowValue } }?.efforts ?: EFFORTS
                            if (effort !in takes) effort = ""
                        }
                        .padding(horizontal = 8.dp, vertical = 9.dp),
                ) {
                    Text(if (on) "●" else "○", fontFamily = Mono, fontSize = 12.sp, color = if (on) Flame.Blue else Flame.Dim)
                    Spacer(Modifier.width(10.dp))
                    Text(name, fontFamily = Mono, fontSize = 13.sp, color = Flame.Text, modifier = Modifier.width(132.dp))
                    Text(what, style = MaterialTheme.typography.bodySmall, color = Flame.Dim)
                }
            }
            rule("effort")
            val chosen = efforts.indexOf(effort.ifEmpty { now?.effort.orEmpty() }) + 1
            if (efforts.isEmpty()) {
                Text("This model does not think: it takes no effort.", style = MaterialTheme.typography.bodySmall, color = Flame.Dim)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                efforts.forEachIndexed { i, e ->
                    val lit = i + 1 <= chosen
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier.weight(1f).clip(RoundedCornerShape(4.dp)).clickable { effort = if (effort == e) "" else e }.padding(vertical = 4.dp),
                    ) {
                        Box(
                            contentAlignment = Alignment.BottomCenter,
                            modifier = Modifier.fillMaxWidth().height(36.dp).border(1.dp, Flame.LineStrong, RoundedCornerShape(3.dp)).padding(2.dp),
                        ) {
                            Box(
                                Modifier
                                    .fillMaxWidth()
                                    .fillMaxHeight((i + 1) / efforts.size.toFloat())
                                    .background(
                                        if (lit) Brush.verticalGradient(listOf(Flame.Core, Flame.Blue)) else Brush.verticalGradient(listOf(Flame.S2, Flame.S2)),
                                        RoundedCornerShape(2.dp),
                                    ),
                            )
                        }
                        Spacer(Modifier.height(5.dp))
                        Text(
                            if (e == "medium") "med" else e,
                            fontFamily = Mono,
                            fontSize = 11.sp,
                            color = if (i + 1 == chosen) Flame.Text else Flame.Dim,
                            fontWeight = if (i + 1 == chosen) FontWeight.SemiBold else FontWeight.Normal,
                        )
                    }
                }
            }
            Text(
                "# from the next reply on; a session under saarthi run gets /model and /effort typed at its terminal",
                fontFamily = Mono, fontSize = 11.sp, lineHeight = 15.sp, color = Flame.Dim,
                modifier = Modifier.padding(top = 12.dp),
            )
            Row(horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().padding(top = 12.dp)) {
                TextButton(onClick = dismiss) { Text("cancel", fontFamily = Mono, color = Flame.Dim) }
                Spacer(Modifier.width(8.dp))
                Button(
                    onClick = { pick(model, effort) },
                    enabled = model.isNotEmpty() || effort.isNotEmpty(),
                    shape = RoundedCornerShape(4.dp),
                ) { Text("switch ⏎", fontFamily = Mono, fontWeight = FontWeight.Bold) }
            }
        }
    }
}
