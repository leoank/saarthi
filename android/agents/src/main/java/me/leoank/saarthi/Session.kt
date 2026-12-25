package me.leoank.saarthi

import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import android.net.Uri
import androidx.activity.result.PickVisualMediaRequest
import androidx.compose.foundation.Image
import androidx.compose.foundation.horizontalScroll
import androidx.compose.material.icons.filled.AddPhotoAlternate
import androidx.compose.material.icons.filled.PhotoCamera
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicNone
import kotlin.math.roundToInt
import uniffi.saarthi_core.ModelChoice
import uniffi.saarthi_core.ModelInUse
import uniffi.saarthi_core.modelName
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.material3.Button
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Done
import androidx.compose.material.icons.filled.DoneAll
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.ExpandLess
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.Terminal
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material3.LocalContentColor
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.saarthi_core.QueuedPrompt
import uniffi.saarthi_core.ConversationView
import uniffi.saarthi_core.Found
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Row
import uniffi.saarthi_core.RowKind
import uniffi.saarthi_core.TurnSummary
import uniffi.saarthi_core.isEditTool
import uniffi.saarthi_core.toolVerb
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.typedAnswer
import uniffi.saarthi_core.BackgroundTask

/** One session: its requests waiting at the top, the conversation live, and a prompt
 *  box; interrupt when the session runs under `saarthi run` or was spawned, kill for any. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SessionScreen(
    model: AgentsModel,
    snackbar: SnackbarHostState,
    nodeId: String,
    sessionId: String,
    findFirst: String?,
    back: () -> Unit,
    openHealth: () -> Unit,
    /** Opens what the session changed, where its node lists a service for it (ADR-0095). */
    openChanges: () -> Unit = {},
    /** Opens another session of the same node, by id: one a resume forked into. */
    openSession: (String) -> Unit = {},
    /** Opens a session on any node: one this session was forked into (ADR-0087). */
    openForked: (nodeId: String, sessionId: String) -> Unit = { _, _ -> },
) {
    // Opened by whoever came here (ADR-0076); it streams while this screen shows it.
    val v = model.opened(nodeId, sessionId) ?: return
    DisposableEffect(v) {
        model.shown(v)
        onDispose { model.hidden(v) }
    }
    val live = model.conn.session(nodeId, sessionId)
    val s = live ?: v.session
    val ended = live == null
    val node = model.conn.node(nodeId)?.name ?: "node"
    var menu by remember { mutableStateOf(false) }
    var confirmKill by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    var forking by remember { mutableStateOf(false) }
    // A prompt that resumes the session, on its way: it stays in the bar until it was taken.
    var resuming by remember { mutableStateOf(false) }
    var pickModel by remember { mutableStateOf(false) }
    var showShells by remember { mutableStateOf(false) }
    var showUsage by remember { mutableStateOf(false) }
    // Search in this session: the words, null while not searching; which match is shown.
    var find by remember(nodeId, sessionId) { mutableStateOf(findFirst) }
    // Matches count from the oldest; null is the newest, where a search starts, so lines
    // arriving in a live session do not move the one shown.
    var findAt by remember(nodeId, sessionId) { mutableStateOf<Int?>(null) }
    var findCount by remember(nodeId, sessionId) { mutableStateOf(0) }
    val clipboard = LocalClipboardManager.current
    // The session's unsent draft, kept by the model so it outlives this screen.
    var text by remember(nodeId, sessionId) { mutableStateOf(model.draft(nodeId, sessionId)) }
    LaunchedEffect(nodeId, sessionId, text) { model.setDraft(nodeId, sessionId, text) }
    // The draft the hub keeps, typed here or on another client (item 7): it replaces the box
    // unless this one was typed in just now.
    LaunchedEffect(nodeId, sessionId) { model.loadDraft(nodeId, sessionId) }
    val remote = model.conn.drafts["$nodeId/$sessionId"]
    LaunchedEffect(remote) {
        if (remote != null && model.draftReplaces(nodeId, sessionId, remote.text, text)) text = remote.text
    }
    val tokensIn = v.usage.sumOf { it.inputTokens }
    val tokensOut = v.usage.sumOf { it.outputTokens }
    val cost = v.usage.sumOf { it.costUsd }

    CompositionLocalProvider(LocalWrap provides Wrap(model.wrap, model::toggleWrap)) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        if (find != null) {
                            val focus = remember { FocusRequester() }
                            LaunchedEffect(Unit) { focus.requestFocus() }
                            BasicTextField(
                                value = find.orEmpty(),
                                onValueChange = { find = it; findAt = null },
                                singleLine = true,
                                textStyle = MaterialTheme.typography.titleMedium.copy(color = MaterialTheme.colorScheme.onSurface),
                                cursorBrush = SolidColor(Flame.Core),
                                decorationBox = { field ->
                                    Box(contentAlignment = Alignment.CenterStart) {
                                        if (find.isNullOrEmpty()) {
                                            Text("Search this session", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        }
                                        field()
                                    }
                                },
                                modifier = Modifier.fillMaxWidth().focusRequester(focus),
                            )
                            return@TopAppBar
                        }
                        Column {
                            Text(s.title(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                listOf(
                                    if (s.gitBranch.isNotBlank()) "$node:${s.repo()}@${s.gitBranch}" else node,
                                    // The tailnet its machine's link came over (ADR-0076).
                                    model.conn.node(nodeId)?.tailnet?.let(::netLabel),
                                    when {
                                        ended -> "ended"
                                        model.pendingFor(s).isNotEmpty() -> "waiting for you"
                                        s.busy -> "working"
                                        else -> "idle"
                                    },
                                    when {
                                        s.wrapped -> "saarthi run"
                                        s.spawned && s.profile.isNotEmpty() -> "spawned in ${s.profile}"
                                        s.spawned -> "spawned"
                                        else -> "started outside saarthi"
                                    },
                                    model.contextOf(s)?.takeIf { it.maxTokens > 0uL }?.let {
                                        "context ${(it.usedTokens.toDouble() * 100 / it.maxTokens.toDouble()).roundToInt()}%"
                                    },
                                    if (tokensIn + tokensOut > 0uL) "${thousands(tokensIn)} in · ${thousands(tokensOut)} out" + (if (cost > 0.0) " · ${dollars(cost)}" else "") else null,
                                ).filterNotNull().joinToString(" · "),
                                style = MonoMeta,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    },
                    navigationIcon = { IconButton(onClick = back) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                    actions = {
                        if (find != null) {
                            if (find.orEmpty().trim().length >= 2) {
                                Text(
                                    if (findCount == 0) "none" else "${(findAt ?: (findCount - 1)) + 1} of $findCount",
                                    style = MaterialTheme.typography.labelLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            // Up to the older match, down to the newer, around at the ends.
                            val at = findAt ?: (findCount - 1)
                            IconButton(onClick = { findAt = (at - 1).mod(findCount.coerceAtLeast(1)) }, enabled = findCount > 1) {
                                Icon(Icons.Filled.KeyboardArrowUp, "Older match")
                            }
                            IconButton(onClick = { findAt = (at + 1).mod(findCount.coerceAtLeast(1)) }, enabled = findCount > 1) {
                                Icon(Icons.Filled.KeyboardArrowDown, "Newer match")
                            }
                            IconButton(onClick = { find = null }) { Icon(Icons.Filled.Close, "Stop searching") }
                            return@TopAppBar
                        }
                        IconButton(onClick = { find = ""; findAt = null }) { Icon(Icons.Filled.Search, "Search this session") }
                        WrapButton()
                        Box {
                            IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, "More") }
                            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                                DropdownMenuItem(text = { Text("About this session") }, onClick = { menu = false; model.loadAbout(s); showUsage = true })
                                if (model.conn.node(nodeId)?.let { it.connected && CHANGES_SERVICE in it.services } == true) {
                                    DropdownMenuItem(text = { Text("Changes") }, onClick = { menu = false; openChanges() })
                                }
                                DropdownMenuItem(text = { Text("Node health") }, onClick = { menu = false; openHealth() })
                                // For `claude --resume <id>` at a terminal; the rest of the session's
                                // facts come with About (phase PHS-20261117-f22kxe item 19).
                                DropdownMenuItem(
                                    text = { Text("Copy session id") },
                                    onClick = {
                                        menu = false
                                        clipboard.setText(AnnotatedString(s.id))
                                        model.conn.say("Session id copied: ${s.id}")
                                    },
                                )
                                if ((s.wrapped || s.spawned) && !ended) {
                                    DropdownMenuItem(
                                        text = { Text("Interrupt") },
                                        onClick = { menu = false; model.interrupt(s, null) },
                                    )
                                }
                                // Onto a machine, this or another, in a directory there (ADR-0087).
                                if (model.conn.nodes.any { it.connected && it.spawnRoots.isNotEmpty() }) {
                                    DropdownMenuItem(text = { Text("Fork to…") }, onClick = { menu = false; forking = true })
                                }
                                if (ended && model.resumable(s)) {
                                    DropdownMenuItem(
                                        text = { Text("Resume") },
                                        onClick = { menu = false; model.resume(s, "", forked = openSession) },
                                    )
                                }
                                if (!ended) {
                                    DropdownMenuItem(
                                        text = { Text("Kill session", color = MaterialTheme.colorScheme.error) },
                                        onClick = { menu = false; confirmKill = true },
                                    )
                                } else {
                                    DropdownMenuItem(
                                        text = { Text("Delete session", color = MaterialTheme.colorScheme.error) },
                                        onClick = { menu = false; confirmDelete = true },
                                    )
                                }
                            }
                        }
                    },
                )
            },
            snackbarHost = { SnackbarHost(snackbar) },
            bottomBar = {
                if (!ended) {
                    val waiting = model.pendingFor(s)
                    // A single question waiting takes what is typed as its answer: an option's
                    // number, or the person's own words (phase PHS-20261117-f22kxe item 2).
                    val asked = waiting.singleOrNull()?.takeIf { it.id !in model.answered && typedAnswer(it, "1") != null }
                    Column {
                        // What waits on the person sits above the bar, not in the scroll.
                        val maxBody = (LocalConfiguration.current.screenHeightDp * 0.35f).dp
                        val since = shownSince(waiting.map { it.id })
                        for (p in waiting) key(p.id) {
                            PendingCard(model, p, null, since, Modifier.padding(horizontal = 12.dp, vertical = 4.dp), maxBody = maxBody)
                        }
                        // A question its transcript shows open that the hub no longer holds
                        // (phase items 26 and 27).
                        val open = remember(v.version, v.rows) { v.view.openQuestion() }
                        if (waiting.isEmpty() && open != null) {
                            OpenQuestionCard(model, s, open, Modifier.padding(horizontal = 12.dp, vertical = 4.dp), maxBody = maxBody)
                        }
                        // Prompts the node holds until this turn ends, oldest first.
                        for (q in model.queueOf(s)) {
                            QueuedBubble(q, sendNow = { model.unqueue(s, q, true) }, discard = { model.unqueue(s, q, false) })
                        }
                        // The shells Claude runs in the background, as Claude Code counts them.
                        if (s.backgroundTasks.isNotEmpty()) {
                            ShellsStrip(s.backgroundTasks) { showShells = true }
                        }
                        PromptBar(
                            text, { text = it },
                            stoppable = s.wrapped || s.spawned,
                            busy = s.busy,
                            waiting = waiting.isNotEmpty(),
                            answering = asked != null,
                            outgoing = "${s.nodeId}/${s.id}" in model.outgoing,
                            modelInUse = model.modelOf(s),
                            mode = s.permissionMode,
                            suggestion = s.promptSuggestion,
                            // Switched where the node can: spawned, or under saarthi run.
                            pickMode = if ((s.wrapped || s.spawned) && !ended) ({ m -> model.setPermissionMode(s, m) }) else null,
                            // A session started outside saarthi run: shown, not switched.
                            pickModel = if (s.wrapped || s.spawned) ({ pickModel = true }) else null,
                            reconnecting = model.conn.reconnecting,
                            notSent = model.notSent["${s.nodeId}/${s.id}"],
                            photos = model.photosOf(s),
                            attachPhotos = { model.attach(s, it) },
                            detachPhoto = { model.detach(s, it) },
                            send = {
                                val answer = asked?.let { typedAnswer(it, text) }
                                if (asked != null && answer != null) {
                                    model.answer(asked, answer)
                                    text = ""
                                } else model.prompt(s, text.trim()) { text = "" }
                            },
                            stop = {
                                when {
                                    // Photos ride on a prompt only: interrupt, then send it.
                                    model.photosOf(s).isNotEmpty() -> {
                                        model.interrupt(s, null)
                                        model.prompt(s, text.trim()) { text = "" }
                                    }
                                    text.isBlank() -> model.interrupt(s, null)
                                    else -> model.interrupt(s, text.trim()) { text = "" }
                                }
                            },
                        )
                    }
                } else if (model.resumable(s)) {
                    // Sending resumes the session in place with the text as its next turn.
                    PromptBar(
                        text, { text = it },
                        stoppable = false,
                        busy = false,
                        waiting = false,
                        resuming = true,
                        outgoing = resuming,
                        send = {
                            resuming = true
                            model.resume(s, text, { through -> resuming = false; if (through) text = "" }, openSession)
                        },
                        stop = {},
                    )
                }
            },
        ) { padding ->
            Column(Modifier.fillMaxSize().padding(padding)) {
                if (model.conn.reconnecting) {
                    Surface(color = MaterialTheme.colorScheme.errorContainer, modifier = Modifier.fillMaxWidth()) {
                        Caption("Reconnecting to ${model.conn.hubName}…", color = MaterialTheme.colorScheme.onErrorContainer)
                    }
                }
                if (ended) {
                    Surface(color = MaterialTheme.colorScheme.surfaceVariant, modifier = Modifier.fillMaxWidth()) {
                        Caption(
                            if (model.resumable(s)) "This session has ended · send a prompt to resume it here"
                            else "This session has ended"
                        )
                    }
                }
                // *Edit and resend* puts a prompt back in the bar, in place of what was there.
                Conversation(
                    model, v, s, Modifier.weight(1f), edit = { text = it },
                    find = find, findAt = findAt, found = { n -> findCount = n; if ((findAt ?: 0) >= n) findAt = null },
                )
            }
        }
    }

    if (showUsage) {
        AboutSheet(model, v, s, node, ended, dismiss = { showUsage = false }) { clipboard.setText(AnnotatedString(s.id)) }
    }

    if (showShells) {
        ShellsSheet(model, s, dismiss = { showShells = false })
    }

    if (pickModel) {
        LaunchedEffect(Unit) { model.conn.loadModels() }
        ModelPicker(model.modelOf(s), model.conn.modelChoices(s.claudeToken), dismiss = { pickModel = false }) { m, e ->
            pickModel = false
            model.setModel(s, m, e)
        }
    }

    if (forking) {
        val spawnable = model.conn.nodes.filter { it.connected && it.spawnRoots.isNotEmpty() }
        if (spawnable.isEmpty()) forking = false
        else NewSessionDialog(model, spawnable, model.conn.claudeTokens, dismiss = { forking = false }, forkOf = s) { to, cwd, prompt, m, create, _, _, token ->
            forking = false
            model.fork(s, to, cwd, prompt, m, create, token) { id -> openForked(to, id) }
        }
    }

    if (confirmDelete) {
        DeleteDialog(s.title(), dismiss = { confirmDelete = false }) {
            confirmDelete = false
            model.deleteSession(s) { back() }
        }
    }

    if (confirmKill) {
        AlertDialog(
            onDismissRequest = { confirmKill = false },
            title = { Text("Kill “${s.title()}”?") },
            text = {
                Text(
                    if (s.wrapped || s.spawned) "Claude Code in ${s.cwd} is stopped at once. Nothing is saved beyond its transcript."
                    else "Claude Code in ${s.cwd} was started outside saarthi: it gets SIGTERM, and if it runs in a terminal, that terminal's session ends. Nothing is saved beyond its transcript."
                )
            },
            confirmButton = {
                TextButton(onClick = { confirmKill = false; model.kill(s); back() }) {
                    Text("Kill", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { confirmKill = false }) { Text("Cancel") } },
        )
    }
}

/** A row's item, with a tool call's result attached to it. */
private data class Entry(val item: Item, val result: Item?)

/** The rows of an open session's view, fetched a page at a time as the list asks for them;
 *  made again whenever the view changes ([OpenSession.version]). */
private class RowsWindow(private val view: ConversationView, val size: Int, private val fresh: () -> Boolean) {
    private val pages = HashMap<Int, List<Row>>()

    /** Null outside, and for what was not asked for before the view changed: the list may be measured between that
     *  change and its next composition, and what stands in this row's place by then, or nothing, ends the app. */
    fun getOrNull(i: Int): Row? {
        val p = i / PAGE
        if (i !in 0 until size) return null
        return (pages[p] ?: if (fresh()) view.rows((p * PAGE).toUInt(), PAGE.toUInt()).also { pages[p] = it } else null)?.getOrNull(i - p * PAGE)
    }

    private companion object { const val PAGE = 64 }
}

@Composable
private fun Conversation(
    model: AgentsModel,
    v: OpenSession,
    s: SessionInfo,
    modifier: Modifier,
    edit: (String) -> Unit,
    find: String? = null,
    findAt: Int? = null,
    found: (Int) -> Unit = {},
) {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // Every row, from the session's view in the core (ADR-0083): a finished turn folds under
    // its header unless opened (phase PHS-20261117-f22kxe item 1), the running one stays open,
    // and each row's key stays with it as older pages come in above, so the list keeps its
    // place. The list is lazy: only the rows on screen are fetched and composed.
    val version = v.version
    val rows = remember(version) { RowsWindow(v.view, v.rows) { v.version == version } }
    val sent = v.sending
    val waiting = model.pendingFor(s)
    val ended = model.conn.sessions.none { it.nodeId == s.nodeId && it.id == s.id }
    val working = s.busy && !ended && waiting.isEmpty()
    // The person's last prompt: one still being sent, else the last in the transcript.
    val lastPrompt = if (sent.isNotEmpty()) rows.size + sent.size - 1 else remember(version) { v.view.lastPromptRow()?.toInt() ?: -1 }
    val promptShown by remember(lastPrompt) {
        derivedStateOf { lastPrompt < 0 || list.layoutInfo.visibleItemsInfo.any { it.index == lastPrompt } }
    }
    // Follow new items while the person stays at the end. Only their own drag decides
    // otherwise (a programmatic scroll never does): once it settles, follow again if it
    // ended at the bottom, else stop until they come back down or tap the jump button.
    val atBottom by remember { derivedStateOf { !list.canScrollForward } }
    var stick by remember { mutableStateOf(true) }
    var dragged by remember { mutableStateOf(false) }
    LaunchedEffect(list) {
        list.interactionSource.interactions.collect { if (it is DragInteraction.Start) dragged = true }
    }
    LaunchedEffect(list.isScrollInProgress) {
        if (!list.isScrollInProgress && dragged) {
            dragged = false
            stick = !list.canScrollForward
        }
    }
    val count = rows.size + sent.size + (if (working) 1 else 0)
    // While searching, the match shown holds the view, not the end.
    val searching = (find?.trim()?.length ?: 0) >= 2
    LaunchedEffect(count) {
        if (count > 0 && stick && !searching) list.scrollToItem(count - 1, Int.MAX_VALUE)
    }
    // Search in the session: every entry whose text has the words, oldest first; the one
    // shown (the newest unless one was picked) opens its turn if folded, and is scrolled to
    // and marked.
    val query = find?.trim().orEmpty()
    val matches: List<Found> = remember(version, query) {
        if (query.length < 2) emptyList() else v.view.find(query)
    }
    LaunchedEffect(matches.size) { found(matches.size) }
    val at = findAt ?: matches.lastIndex
    val current = matches.getOrNull(at)?.seq
    // Again once every older page is in: pages coming in above move what was found.
    LaunchedEffect(current, query, v.olderMore) {
        val found = matches.getOrNull(at) ?: return@LaunchedEffect
        if (found.hidden) model.setTurnOpen(s, found.turnStart, true)
        stick = false
        v.view.rowOf(found.index)?.let { list.animateScrollToItem(it.toInt()) }
    }
    // Older pages: near the top, the next comes in; a search brings them all, so it finds
    // what was said before the session opened.
    val nearTop by remember { derivedStateOf { list.firstVisibleItemIndex <= 2 } }
    LaunchedEffect(nearTop, v.olderMore, v.olderLoading, query.length >= 2, rows.size == 0) {
        if ((nearTop || query.length >= 2) && rows.size > 0 && v.olderMore && !v.olderLoading) model.loadOlder(v)
    }
    // The person's prompts, for the minimap at the edge.
    val prompts = remember(version) { v.view.prompts().map { it.row.toInt() to it.text } }
    val inView by remember {
        derivedStateOf { list.layoutInfo.visibleItemsInfo.let { v -> if (v.isEmpty()) IntRange.EMPTY else v.first().index..v.last().index } }
    }
    Box(modifier.fillMaxSize()) {
        if (rows.size == 0 && waiting.isEmpty()) {
            Empty("Nothing here yet", "The conversation appears as the session's transcript is written.")
        }
        // A long press selects text to copy, as in any other app.
        CompositionLocalProvider(LocalFind provides if (searching) query else "", LocalPhotos provides model.photoDir(s)) {
        SelectionContainer {
        LazyColumn(
            state = list,
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            items(rows.size, key = { i -> rows.getOrNull(i)?.key ?: "not here $i" }) { i ->
                val row = rows.getOrNull(i) ?: return@items
                when (row.kind) {
                    RowKind.HEADER -> {
                        val summary = row.summary!!
                        TurnHeader(summary, row.open, working = working && !summary.finished) {
                            model.setTurnOpen(s, row.turnStart, !row.open)
                        }
                    }
                    RowKind.SHOWN -> {
                        val e = Entry(row.item, row.result)
                        row.captionMs?.let { ms ->
                            Caption(whenLabel(ms), Modifier.padding(top = if (i == 0) 0.dp else 8.dp))
                        }
                        // The match shown, framed in amber; its words, and every other match's,
                        // are marked in the text.
                        val marked = current != null && e.item.seq == current
                        Box(
                            if (marked) Modifier
                                .background(Flame.soft(Flame.Hot, 0.08f), RoundedCornerShape(4.dp))
                                .border(1.dp, Flame.soft(Flame.Hot, 0.55f), RoundedCornerShape(4.dp))
                                .padding(horizontal = 6.dp, vertical = 2.dp)
                            else Modifier,
                        ) {
                            ConversationRow(e, s.cwd, delivered = e.item.role == Role.USER && e.item.text in v.delivered, edit = edit)
                        }
                    }
                }
            }
            itemsIndexed(sent, key = { _, x -> "sent" + x.timeMs }) { _, x ->
                SentTurn(x)
            }
            if (working) item(key = "working") { Working(v) }
        }
        }
        }
        // An older page coming in: over the list, so its rows keep their places.
        if (v.olderLoading) {
            CircularProgressIndicator(
                Modifier.align(Alignment.TopCenter).padding(top = 48.dp).size(22.dp),
                strokeWidth = 2.dp,
            )
        }
        if (prompts.size >= 3 && (list.canScrollBackward || list.canScrollForward)) {
            PromptMap(
                prompts,
                inView,
                jump = { row -> stick = false; scope.launch { list.animateScrollToItem(row) } },
                modifier = Modifier.align(Alignment.CenterEnd).fillMaxHeight().padding(vertical = 56.dp),
            )
        }
        AnimatedVisibility(
            visible = !promptShown,
            modifier = Modifier.align(Alignment.TopCenter).padding(top = 8.dp),
        ) {
            Surface(
                onClick = {
                    stick = false
                    scope.launch { list.animateScrollToItem(lastPrompt) }
                },
                shape = RoundedCornerShape(16.dp),
                color = MaterialTheme.colorScheme.secondaryContainer,
                shadowElevation = 2.dp,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(start = 10.dp, end = 14.dp, top = 6.dp, bottom = 6.dp)) {
                    Icon(Icons.Filled.KeyboardArrowUp, null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("Your last prompt", style = MaterialTheme.typography.labelLarge)
                }
            }
        }
        AnimatedVisibility(
            visible = !atBottom && rows.size > 0,
            modifier = Modifier.align(Alignment.BottomEnd).padding(16.dp),
        ) {
            SmallFloatingActionButton(onClick = {
                stick = true
                scope.launch { list.animateScrollToItem(count - 1, Int.MAX_VALUE) }
            }) {
                Icon(Icons.Filled.KeyboardArrowDown, "Jump to latest")
            }
        }
    }
}

/** The person's prompts as ticks down the right edge, those on screen bright: a touch or a
 *  drag shows the nearest prompt beside it, and letting go scrolls there. */
@Composable
private fun PromptMap(prompts: List<Pair<Int, String>>, inView: IntRange, jump: (Int) -> Unit, modifier: Modifier) {
    var touched by remember { mutableStateOf<Int?>(null) }
    val bright = MaterialTheme.colorScheme.primary
    val dim = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.45f)
    val latest by rememberUpdatedState(prompts)
    BoxWithConstraints(modifier.width(260.dp)) {
        val height = maxHeight
        fun at(k: Int): Float = if (prompts.size == 1) 0.5f else k.toFloat() / (prompts.size - 1)
        Box(
            Modifier
                .align(Alignment.TopEnd)
                .width(24.dp)
                .fillMaxHeight()
                .pointerInput(Unit) {
                    fun nearest(y: Float): Int {
                        val n = latest.size
                        return if (n <= 1) 0 else ((y / size.height) * (n - 1)).roundToInt().coerceIn(0, n - 1)
                    }
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        down.consume()
                        touched = nearest(down.position.y)
                        while (true) {
                            val change = awaitPointerEvent().changes.firstOrNull() ?: break
                            if (!change.pressed) break
                            change.consume()
                            touched = nearest(change.position.y)
                        }
                        touched?.let { k -> latest.getOrNull(k)?.let { jump(it.first) } }
                        touched = null
                    }
                }
                .drawBehind {
                    prompts.forEachIndexed { k, (row, _) ->
                        val y = size.height * at(k)
                        val lit = row in inView
                        drawLine(
                            if (lit) bright else dim,
                            start = Offset(size.width - 16.dp.toPx(), y),
                            end = Offset(size.width - 4.dp.toPx(), y),
                            strokeWidth = (if (lit) 3 else 2).dp.toPx(),
                            cap = StrokeCap.Round,
                        )
                    }
                },
        )
        touched?.let { k ->
            Surface(
                shape = RoundedCornerShape(12.dp),
                color = MaterialTheme.colorScheme.inverseSurface,
                shadowElevation = 3.dp,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = (-30).dp, y = (height * at(k) - 18.dp).coerceAtLeast(0.dp))
                    .widthIn(max = 220.dp),
            ) {
                Text(
                    prompts.getOrNull(k)?.second.orEmpty(),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.inverseOnSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                )
            }
        }
    }
}

/** A turn's one line: how long Claude worked and what it did, "Worked for 2m 36s · 2 edits ·
 *  3 reads · 1 command", failures in red; *Working…* with a breathing dot while it runs. A
 *  tap opens or folds it. */
@Composable
private fun TurnHeader(summary: TurnSummary, open: Boolean, working: Boolean, toggle: () -> Unit) {
    val parts = summary.parts
    val failed = summary.failed.toInt()
    val label = if (working) "Working…" else "Worked for ${summary.worked}"
    val pulse by rememberInfiniteTransition(label = "pulse").animateFloat(
        initialValue = 0.3f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(900), RepeatMode.Reverse),
        label = "alpha",
    )
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .clickable(onClick = toggle)
            .padding(vertical = 6.dp),
    ) {
        Icon(
            if (open) Icons.Filled.ExpandMore else Icons.Filled.ChevronRight,
            if (open) "Fold this turn" else "Show every step of this turn",
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(6.dp))
        if (working) {
            Box(
                Modifier
                    .size(8.dp)
                    .graphicsLayer { alpha = pulse }
                    .background(MaterialTheme.colorScheme.primary, CircleShape),
            )
            Spacer(Modifier.width(8.dp))
        }
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = if (working) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface)) {
                    append(label)
                }
                withStyle(SpanStyle(color = MaterialTheme.colorScheme.onSurfaceVariant)) {
                    parts.forEach { append(" · $it") }
                }
                if (failed > 0) {
                    withStyle(SpanStyle(color = MaterialTheme.colorScheme.error)) { append(" · $failed failed") }
                }
            },
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** The terminal's shapes, loosely: the person's prompt as a boxed line, Claude's text as
 *  rendered markdown, a tool call as one line with its output folded beneath, thinking
 *  folded, notices as captions. */
@Composable
private fun ConversationRow(e: Entry, cwd: String, delivered: Boolean = false, edit: (String) -> Unit = {}) {
    val item = e.item
    val clipboard = LocalClipboardManager.current
    when (item.role) {
        Role.USER -> Column(horizontalAlignment = Alignment.End, modifier = Modifier.fillMaxWidth()) {
            UserTurn(item.text, ticks = if (delivered) 2 else 0, timeMs = item.timeMs)
            Row {
                TurnAction(Icons.Filled.ContentCopy, "Copy") { clipboard.setText(AnnotatedString(item.text)) }
                TurnAction(Icons.Filled.Edit, "Edit and resend") { edit(item.text) }
            }
        }
        // Claude's text as it reads, unboxed; its time and the copies under it.
        Role.ASSISTANT -> Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
            Markdown(item.text, Modifier.fillMaxWidth())
            Row(verticalAlignment = Alignment.CenterVertically) {
                var copy by remember { mutableStateOf(false) }
                Box {
                    TurnAction(Icons.Filled.ContentCopy, "Copy") { copy = true }
                    DropdownMenu(expanded = copy, onDismissRequest = { copy = false }) {
                        DropdownMenuItem(text = { Text("Copy as Markdown") }, onClick = {
                            copy = false
                            clipboard.setText(AnnotatedString(item.text))
                        })
                        DropdownMenuItem(text = { Text("Copy as text") }, onClick = {
                            copy = false
                            clipboard.setText(AnnotatedString(plainText(item.text)))
                        })
                    }
                }
                Spacer(Modifier.weight(1f))
                Text(
                    clockTime(item.timeMs),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                )
            }
        }
        Role.THINKING -> Folded(
            label = "Thinking",
            summary = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        ) {
            Text(
                item.text,
                style = MaterialTheme.typography.bodyMedium,
                fontStyle = FontStyle.Italic,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = 24.dp, top = 4.dp),
            )
        }
        Role.TOOL -> ToolCall(item, e.result, cwd)
        Role.TOOL_RESULT -> {
            var open by remember(item.seq) { mutableStateOf(false) }
            Box(Modifier.fillMaxWidth().clickable { open = !open }) { Output(item, open) }
        }
        // Claude Code's summary for itself after a compaction: folded, as it is not the person's.
        Role.COMPACTION -> Folded(
            label = "Compaction summary",
            summary = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        ) {
            Markdown(item.text, Modifier.fillMaxWidth().padding(start = 24.dp, top = 4.dp))
        }
        Role.SYSTEM -> Caption(item.text)
        Role.DAEMON -> Caption(item.text.uppercase(), color = MaterialTheme.colorScheme.error)
        Role.TURN -> Text(
            item.text,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.End,
            modifier = Modifier.fillMaxWidth().padding(top = 2.dp, bottom = 6.dp),
        )
    }
}

/** Claude is on a turn: a turning star, how long since the prompt that began it and the
 *  tokens it has written since, as Claude Code counts them (phase item 30). Taken from the
 *  turn, not from when this was drawn, so scrolling it away and back does not start it over. */
@Composable
private fun Working(v: OpenSession) {
    val turn by rememberInfiniteTransition(label = "working").animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(2400, easing = LinearEasing)),
        label = "turn",
    )
    var progress by remember { mutableStateOf(v.working()) }
    var now by remember { mutableStateOf(System.currentTimeMillis()) }
    LaunchedEffect(v) {
        while (true) {
            progress = v.working()
            now = System.currentTimeMillis()
            delay(1000)
        }
    }
    val label = progress?.let { p ->
        val took = uniffi.saarthi_core.elapsed((now - p.sinceMs).coerceAtLeast(0L).toULong())
        p.outputTokens?.let { "Working… $took · ↓ ${thousands(it)} tokens" } ?: "Working… $took"
    } ?: "Working…"
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
        Text(
            "✻",
            color = MaterialTheme.colorScheme.primary,
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.graphicsLayer { rotationZ = turn },
        )
        Spacer(Modifier.width(8.dp))
        Text(
            label,
            style = MaterialTheme.typography.bodyMedium,
            fontStyle = FontStyle.Italic,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** A prompt the hub took from here, before the transcript echoes it: one tick, and the
 *  node's note under it. */
@Composable
private fun SentTurn(x: Sent) {
    Column(Modifier.fillMaxWidth()) {
        UserTurn(x.text, ticks = 1, timeMs = x.timeMs)
        x.note?.let {
            Text(
                it,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.End,
                modifier = Modifier.fillMaxWidth().padding(end = 8.dp, bottom = 4.dp),
            )
        }
    }
}

/** A prompt as a shell shows what was typed (ADR-0069): `❯` in the accent, the words, its
 *  time and ticks at the end, on a faint raised band. */
@Composable
private fun UserTurn(text: String, ticks: Int = 0, timeMs: Long? = null) {
    BoxWithConstraints(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Row(
            verticalAlignment = Alignment.Bottom,
            modifier = Modifier
                .fillMaxWidth()
                .background(Brush.horizontalGradient(listOf(Flame.S1, Color.Transparent)), RoundedCornerShape(4.dp))
                .padding(start = 8.dp, end = 4.dp, top = 7.dp, bottom = 7.dp),
        ) {
            Text("❯ ", fontFamily = Mono, fontWeight = FontWeight.Bold, color = Flame.Agents, style = MaterialTheme.typography.bodyLarge)
            // Photos the node saved and named in the text (ADR-0071) show as tags under it.
            val (words, images) = remember(text) { splitImages(text) }
            Column(Modifier.weight(1f, fill = false)) {
                if (words.isNotEmpty()) {
                    Text(
                        found(words),
                        style = MaterialTheme.typography.bodyLarge,
                        fontFamily = if (words.startsWith("! ")) Mono else FontFamily.Default,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                }
                // Each photo as this phone kept it when it sent it; one sent from elsewhere,
                // which it has no copy of, as a tag with its name.
                val dir = LocalPhotos.current
                if (images.isNotEmpty()) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(top = 6.dp).horizontalScroll(rememberScrollState())) {
                        for (path in images) SentPhoto(path.substringAfterLast('/').replace(Regex("^\\d+-\\d+-"), ""), dir)
                    }
                }
            }
            if (timeMs != null) {
                Text(
                    clockTime(timeMs),
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                    modifier = Modifier.padding(start = 10.dp, end = if (ticks > 0) 4.dp else 0.dp),
                )
            }
            if (ticks > 0) {
                Icon(
                    if (ticks >= 2) Icons.Filled.DoneAll else Icons.Filled.Done,
                    contentDescription = if (ticks >= 2) "In the transcript" else "Sent",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                    modifier = Modifier.padding(bottom = 2.dp).size(14.dp),
                )
            }
        }
    }
}

/** Where the open session's sent photos are kept on this phone (ADR-0071). */
private val LocalPhotos = androidx.compose.runtime.compositionLocalOf<java.io.File?> { null }

/** A photo in a sent prompt: its thumbnail from this phone's copy, opened full size on a
 *  tap; with no copy, its name as a tag. */
@Composable
private fun SentPhoto(name: String, dir: java.io.File?) {
    val file = dir?.let { java.io.File(it, name) }
    val image by androidx.compose.runtime.produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, file) {
        value = file?.takeIf { it.isFile }?.let { f ->
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                runCatching { android.graphics.BitmapFactory.decodeFile(f.path)?.asImageBitmap() }.getOrNull()
            }
        }
    }
    var open by remember { mutableStateOf(false) }
    val shown = image
    if (shown == null) {
        Text(
            "▣ $name",
            style = MonoMeta,
            color = Flame.Soft,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.background(Flame.S2, RoundedCornerShape(3.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
        )
        return
    }
    Image(
        shown,
        name,
        contentScale = ContentScale.Crop,
        modifier = Modifier
            .size(96.dp)
            .clip(RoundedCornerShape(4.dp))
            .border(1.dp, Flame.LineStrong, RoundedCornerShape(4.dp))
            .clickable { open = true },
    )
    if (open) {
        androidx.compose.ui.window.Dialog(
            onDismissRequest = { open = false },
            properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false),
        ) {
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier.fillMaxSize().background(Color.Black).clickable { open = false },
            ) {
                Image(shown, name, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
            }
        }
    }
}

/** A prompt's words, and the paths of the photos the node added after them as
 *  `[Image: <path>]` lines (ADR-0071). */
private fun splitImages(text: String): Pair<String, List<String>> {
    val image = Regex("""^\[Image: (.+)]$""")
    val lines = text.trimEnd().lines()
    val tail = lines.takeLastWhile { image.matches(it.trim()) }
    if (tail.isEmpty()) return text to emptyList()
    return lines.dropLast(tail.size).joinToString("\n").trimEnd() to tail.map { image.find(it.trim())!!.groupValues[1] }
}

/** A small action under a turn: an icon and a word, quiet until tapped. */
@Composable
private fun TurnAction(icon: ImageVector, label: String, onClick: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClick = onClick).padding(horizontal = 6.dp, vertical = 4.dp),
    ) {
        Icon(icon, null, Modifier.size(14.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(label, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(start = 4.dp))
    }
}

/** Markdown as plain text, for pasting where it would show as symbols: fences, emphasis,
 *  code ticks and heading marks go; a link keeps its text and its address. */
internal fun plainText(md: String): String = md.lines()
    .filterNot { it.trimStart().startsWith("```") }
    .joinToString("\n") { line ->
        line.replace(Regex("^#{1,6}\\s+"), "")
            .replace(Regex("\\[([^\\]]+)]\\(([^)]+)\\)"), "$1 ($2)")
            .replace(Regex("(\\*\\*|__)(.+?)\\1"), "$2")
            .replace(Regex("(?<![\\w*])[*_](\\S(?:.*?\\S)?)[*_](?![\\w*])"), "$1")
            .replace("`", "")
    }

private fun toolIcon(tool: String): ImageVector = when (tool) {
    "Bash", "Monitor" -> Icons.Filled.Terminal
    "Edit", "Write", "NotebookEdit", "MultiEdit" -> Icons.Filled.Edit
    "Read", "Grep", "Glob", "ToolSearch" -> Icons.Filled.Search
    "WebFetch", "WebSearch" -> Icons.Filled.Language
    else -> Icons.Filled.Build
}

/** "Bash  cargo test" with its output folded to one line: the count of lines, or the
 *  error's first line; a tap opens the output and the call's detail. A tool's verb and
 *  whether it edits come from the core, as the terminal says them too. */
@Composable
private fun ToolCall(call: Item, result: Item?, cwd: String) {
    // The diff Claude Code computed for the files the call changed shows at once, as the
    // terminal does; without one, an edit's own old and new text or a multi-line command
    // (the file being written, usually) shows instead. Everything else folds until tapped.
    val diff = result?.diff
    val script = call.tool == "Bash" && call.detail?.contains('\n') == true
    var open by remember(call.seq) { mutableStateOf(diff == null && (isEditTool(call.tool) || script)) }
    // A path under the session's directory reads better without it.
    val headline = call.text.removePrefix(cwd.trimEnd('/') + "/")
    // A long call (a `git commit -m` with its message) shows its first lines until tapped.
    val more = result != null || call.detail != null || headline.length > 80
    Column(
        Modifier
            .fillMaxWidth()
            .clickable(enabled = more) { open = !open }
            .padding(vertical = 2.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Icon(
                toolIcon(call.tool), null,
                tint = MaterialTheme.colorScheme.secondary,
                modifier = Modifier.padding(top = 2.dp).size(16.dp),
            )
            Spacer(Modifier.width(8.dp))
            Text(toolVerb(call.tool), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.secondary)
            Spacer(Modifier.width(8.dp))
            Text(
                headline,
                fontFamily = Mono,
                style = MaterialTheme.typography.bodySmall,
                maxLines = if (open) Int.MAX_VALUE else 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(top = 2.dp),
            )
            if (more) {
                Icon(
                    if (open) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore, null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
        if (diff != null) DiffBlock(diff, headline, Modifier.padding(start = 24.dp), cwd = cwd)
        if (open) call.detail?.let {
            when {
                isEditTool(call.tool) && diff == null -> DiffBlock(it, headline, Modifier.padding(start = 24.dp))
                isEditTool(call.tool) -> {}
                script -> ScriptBlock(it, headline, Modifier.padding(start = 24.dp))
                // Its questions as asked, as JSON in the core's detail: listed with their options.
                call.tool == "AskUserQuestion" -> CodeBlock(
                    uniffi.saarthi_core.questionsOf(it).joinToString("\n\n") { q ->
                        (if (q.header.isEmpty()) q.question else "${q.header}: ${q.question}") +
                            q.options.mapIndexed { i, o -> "\n  ${i + 1}. $o" }.joinToString("")
                    },
                    Modifier.padding(start = 24.dp),
                )
                else -> CodeBlock(it, Modifier.padding(start = 24.dp))
            }
        }
        if (result != null) Output(result, open && !isEditTool(call.tool) && diff == null)
    }
}

/** A long command shown as the terminal does: the first lines; a tap shows it whole. */
@Composable
private fun ScriptBlock(text: String, title: String, modifier: Modifier = Modifier) {
    var full by remember(text) { mutableStateOf(false) }
    val lines = remember(text) { text.lines() }
    val shown = if (lines.size <= SHORT_LINES) lines else lines.take(FIRST_LINES)
    Column(modifier.clickable { full = true }) {
        CodeBlock(shown.joinToString("\n"))
        if (shown.size < lines.size) MoreLines(lines.size - shown.size)
    }
    if (full) FullScreen(title, lines, close = { full = false }) { Mono(it, MaterialTheme.colorScheme.onSurface) }
}

/** A diff longer than this shows its first lines, the rest full screen. */
private const val SHORT_LINES = 18
private const val FIRST_LINES = 15

/** Removed lines red, added lines green, as the terminal shows an edit; a `=== path` line
 *  names the file (relative to the session's directory), an `@@` line a hunk. A long one
 *  shows its first lines; a tap opens it whole, full screen. */
@Composable
private fun DiffBlock(text: String, title: String, modifier: Modifier = Modifier, cwd: String = "") {
    var full by remember(text) { mutableStateOf(false) }
    val lines = remember(text) { text.lines() }
    val shown = if (lines.size <= SHORT_LINES) lines else lines.take(FIRST_LINES)
    val wrap = LocalWrap.current.on
    Column(
        modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp)
            .background(MaterialTheme.colorScheme.surfaceContainerHigh, RoundedCornerShape(8.dp))
            .clickable { full = true }
            .padding(10.dp),
    ) {
        Column(Modifier.scrollUnlessWrapped(wrap)) {
            for (line in shown) DiffLine(line, cwd)
        }
        if (shown.size < lines.size) MoreLines(lines.size - shown.size)
    }
    if (full) {
        // The file, when the diff covers one, else the call's own headline.
        val file = lines.filter { it.startsWith("=== ") }
            .map { it.removePrefix("=== ").removePrefix(cwd.trimEnd('/') + "/") }
        val name = when (file.size) {
            0 -> title
            1 -> file[0]
            else -> "${file[0]} and ${file.size - 1} more"
        }
        FullScreen(name, lines, close = { full = false }) { DiffLine(it, cwd) }
    }
}

@Composable
private fun DiffLine(line: String, cwd: String) {
    val header = line.startsWith("=== ")
    Mono(
        if (header) line.removePrefix("=== ").removePrefix(cwd.trimEnd('/') + "/") else line,
        when {
            header -> MaterialTheme.colorScheme.secondary
            line.startsWith("@@") -> MaterialTheme.colorScheme.onSurfaceVariant
            line.startsWith("-") -> MaterialTheme.colorScheme.error
            line.startsWith("+") -> Flame.Ok
            else -> MaterialTheme.colorScheme.onSurface
        },
        header,
    )
}

/** One line of code or diff, wrapped or not as the app-wide choice says. */
@Composable
private fun Mono(text: String, color: Color, header: Boolean = false) {
    Text(
        text,
        fontFamily = Mono,
        style = if (header) MaterialTheme.typography.labelLarge else MaterialTheme.typography.bodySmall,
        softWrap = LocalWrap.current.on,
        color = color,
        modifier = if (header) Modifier.padding(top = 4.dp) else Modifier,
    )
}

@Composable
private fun MoreLines(n: Int) {
    Text(
        "… $n more lines · tap to see all",
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(top = 4.dp),
    )
}

/** A diff or a script whole, full screen, one list row per line so a long one scrolls
 *  smoothly; the wrap toggle is in its bar too. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FullScreen(title: String, lines: List<String>, close: () -> Unit, line: @Composable (String) -> Unit) {
    Dialog(onDismissRequest = close, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = { IconButton(onClick = close) { Icon(Icons.Filled.Close, "Close") } },
                    actions = { WrapButton() },
                )
            },
        ) { padding ->
            Box(Modifier.fillMaxSize().padding(padding).scrollUnlessWrapped(LocalWrap.current.on)) {
                LazyColumn(Modifier.fillMaxHeight(), contentPadding = PaddingValues(16.dp)) {
                    items(lines) { line(it) }
                }
            }
        }
    }
}

/** A tool's output: folded to "⎿ 12 lines" (or the error's first line), open as a block. */
@Composable
private fun Output(result: Item, open: Boolean) {
    val text = result.text.trim()
    val lines = if (text.isEmpty()) 0 else text.count { it == '\n' } + 1
    val color = if (result.error) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.padding(start = 24.dp)) {
        if (!open) {
            val summary = when {
                text.isEmpty() -> "no output"
                result.error -> "error · " + text.lineSequence().first()
                lines == 1 && text.length <= 60 -> text
                lines == 1 -> "1 line"
                else -> "$lines lines"
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("⎿", style = MaterialTheme.typography.bodySmall, color = color)
                Spacer(Modifier.width(6.dp))
                Text(
                    summary,
                    fontFamily = Mono,
                    style = MaterialTheme.typography.bodySmall,
                    color = color,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        } else if (text.isNotEmpty()) {
            Text(
                found(text),
                fontFamily = Mono,
                style = MaterialTheme.typography.bodySmall,
                color = color,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 4.dp)
                    .background(MaterialTheme.colorScheme.surfaceContainerLow, RoundedCornerShape(8.dp))
                    .padding(8.dp)
                    .scrollUnlessWrapped(LocalWrap.current.on),
                softWrap = LocalWrap.current.on,
            )
        }
    }
}

/** A labelled line that opens on a tap. */
@Composable
private fun Folded(label: String, summary: String?, tint: androidx.compose.ui.graphics.Color, content: @Composable () -> Unit) {
    var open by remember(label) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().clickable { open = !open }.padding(vertical = 2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("✻", color = tint, style = MaterialTheme.typography.bodySmall)
            Spacer(Modifier.width(8.dp))
            Text(label, style = MaterialTheme.typography.labelLarge, color = tint)
            summary?.let {
                Spacer(Modifier.width(8.dp))
                Text(it, style = MaterialTheme.typography.bodySmall, color = tint, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Spacer(Modifier.weight(1f))
            Icon(if (open) Icons.Filled.ExpandLess else Icons.Filled.ExpandMore, null, tint = tint, modifier = Modifier.size(18.dp))
        }
        if (open) content()
    }
}

/** The prompt box (ADR-0072): the session's state on a line of its own above it, then a
 *  box with `❯` and the text, and under a dashed rule its tools: the model chip, stop and
 *  send on the right. Nothing sits over the state line, so it reads in full. */
@Composable
private fun PromptBar(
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
private fun QueuedBubble(q: QueuedPrompt, sendNow: () -> Unit, discard: () -> Unit) {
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

/** A shell's status as a mark and its colour. */
private fun shellMark(status: String): Pair<String, Color> = when (status) {
    "running" -> "●" to Flame.Core
    "completed" -> "✓" to Color(0xFF6FCF97)
    "failed" -> "✗" to Color(0xFFEB5757)
    "killed", "stopped" -> "■" to Color(0xFFF2C94C)
    else -> "○" to Flame.Dim
}

/** How long a shell has run, or ran: "running 4m", "ran 12s". */
private fun shellTook(t: BackgroundTask, now: Long): String {
    fun span(ms: Long): String {
        val s = (ms / 1000).coerceAtLeast(0)
        return when {
            s < 60 -> "${s}s"
            s < 3600 -> "${s / 60}m"
            else -> "${s / 3600}h ${"%02d".format(s % 3600 / 60)}m"
        }
    }
    return when {
        t.status == "running" && t.startedMs > 0 -> "running ${span(now - t.startedMs)}"
        t.endedMs > 0 && t.startedMs > 0 -> "ran ${span(t.endedMs - t.startedMs)}"
        else -> t.status
    }
}

/** Running first, then the latest started (phase PHS-20261214-rk9bm8 item 8). */
private fun shellOrder(tasks: List<BackgroundTask>): List<BackgroundTask> =
    tasks.sortedWith(compareBy<BackgroundTask> { it.status != "running" }.thenByDescending { it.startedMs })

/** The session's background shells in a line above the prompt bar (phase PHS-20261209-gmam6v
 *  item 17, made to say more in PHS-20261214-rk9bm8 item 8): the shell running longest, what
 *  it does and for how long, and how many more; a tap lists them. */
@Composable
private fun ShellsStrip(tasks: List<BackgroundTask>, open: () -> Unit) {
    val running = shellOrder(tasks).filter { it.status == "running" }
    val ended = tasks.size - running.size
    val now = System.currentTimeMillis()
    val lead = running.minByOrNull { it.startedMs }
    val said = when {
        lead != null -> listOfNotNull(
            lead.description.ifEmpty { lead.command.lineSequence().firstOrNull().orEmpty() },
            shellTook(lead, now),
            (running.size - 1).takeIf { it > 0 }?.let { "+$it running" },
        ).joinToString(" · ")
        else -> if (ended == 1) "1 shell ended" else "$ended shells ended"
    }
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 3.dp)
            .clip(RoundedCornerShape(6.dp))
            .background(Flame.S1)
            .clickable(onClick = open)
            .semantics { contentDescription = "Background shells: $said" }
            .padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Text(if (lead != null) "●" else "○", fontFamily = Mono, fontSize = 11.sp, color = if (lead != null) Flame.Core else Flame.Dim)
        Spacer(Modifier.width(8.dp))
        Text(said, fontFamily = Mono, fontSize = 12.sp, color = Flame.Text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Text("all ›", fontFamily = Mono, fontSize = 12.sp, color = Flame.Dim)
    }
}

/** The session's background shells, running first (phase PHS-20261214-rk9bm8 item 8): each
 *  with what Claude said it does, its whole command, its status and how long it ran; one
 *  opened shows its command to copy and what it wrote, followed every few seconds while it
 *  runs, wrapped or not, and stops it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ShellsSheet(model: AgentsModel, s: SessionInfo, dismiss: () -> Unit) {
    var shown by remember { mutableStateOf<String?>(null) }
    ModalBottomSheet(
        onDismissRequest = dismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Flame.S0,
        shape = RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp),
    ) {
        val now = System.currentTimeMillis()
        Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 20.dp)) {
            val task = shown?.let { id -> s.backgroundTasks.find { it.id == id } }
            if (task == null) {
                val tasks = shellOrder(s.backgroundTasks)
                Text(
                    "Background shells · ${tasks.count { it.status == "running" }} running",
                    fontFamily = Mono, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = Flame.Text,
                )
                Spacer(Modifier.height(8.dp))
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    for (t in tasks) {
                        val running = t.status == "running"
                        val (mark, color) = shellMark(t.status)
                        Row(
                            verticalAlignment = Alignment.Top,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 4.dp)
                                .clip(RoundedCornerShape(6.dp))
                                .background(Flame.S1)
                                .clickable {
                                    shown = t.id
                                    model.loadTaskOutput(s, t.id)
                                }
                                .padding(10.dp),
                        ) {
                            Text(mark, fontFamily = Mono, fontSize = 13.sp, color = color)
                            Spacer(Modifier.width(10.dp))
                            Column(Modifier.weight(1f)) {
                                if (t.description.isNotEmpty()) {
                                    Text(t.description, style = MaterialTheme.typography.bodyMedium, color = Flame.Text)
                                }
                                if (t.command.isNotEmpty()) {
                                    // Whole, wrapped: up to eight lines here, all of it when opened.
                                    Text(t.command, fontFamily = Mono, fontSize = 11.sp, lineHeight = 15.sp, color = Flame.Soft, maxLines = 8, overflow = TextOverflow.Ellipsis)
                                }
                                Text(
                                    listOf(shellTook(t, now), relative(t.startedMs)).filter { it.isNotEmpty() }.joinToString(" · "),
                                    style = MaterialTheme.typography.bodySmall, color = if (running) Flame.Core else Flame.Dim,
                                    modifier = Modifier.padding(top = 2.dp),
                                )
                            }
                            if (running) {
                                TextButton(onClick = { model.stopTask(s, t.id) }) { Text("Stop", color = MaterialTheme.colorScheme.error) }
                            }
                        }
                    }
                }
            } else {
                val running = task.status == "running"
                val (mark, color) = shellMark(task.status)
                var wrap by remember { mutableStateOf(true) }
                // Followed while it runs.
                LaunchedEffect(task.id, running) {
                    while (running) {
                        delay(3_000)
                        model.loadTaskOutput(s, task.id, again = true)
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = { shown = null }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back to the shells", Modifier.size(18.dp)) }
                    Text(
                        task.description.ifEmpty { "Background shell" },
                        style = MaterialTheme.typography.titleSmall, color = Flame.Text, modifier = Modifier.weight(1f),
                    )
                }
                Text(
                    "$mark ${shellTook(task, now)}" + (if (running) " · following" else "") + " · started ${relative(task.startedMs)}",
                    fontFamily = Mono, fontSize = 12.sp, color = color, modifier = Modifier.padding(start = 12.dp),
                )
                if (task.command.isNotEmpty()) {
                    SelectionContainer {
                        Text(
                            task.command, fontFamily = Mono, fontSize = 11.sp, lineHeight = 15.sp, color = Flame.Soft,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(top = 8.dp)
                                .heightIn(max = 160.dp)
                                .verticalScroll(rememberScrollState())
                                .clip(RoundedCornerShape(4.dp))
                                .background(Flame.S1)
                                .padding(10.dp),
                        )
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 4.dp)) {
                    Text("What it wrote", style = MaterialTheme.typography.labelMedium, color = Flame.Dim, modifier = Modifier.weight(1f).padding(start = 4.dp))
                    TextButton(onClick = { wrap = !wrap }) { Text(if (wrap) "No wrap" else "Wrap") }
                    TextButton(onClick = { model.loadTaskOutput(s, task.id, again = true) }) { Text("Again") }
                    if (running) {
                        TextButton(onClick = { model.stopTask(s, task.id) }) { Text("Stop", color = MaterialTheme.colorScheme.error) }
                    }
                }
                val out = model.taskOutput
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 120.dp, max = 420.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(Flame.S1)
                        .padding(10.dp),
                ) {
                    when {
                        out == null -> Text("…", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
                        out.output.isEmpty() -> Text("(nothing yet)", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
                        else -> {
                            // From its end, as a terminal shows what is still coming.
                            val scroll = rememberScrollState()
                            LaunchedEffect(out) { scroll.scrollTo(scroll.maxValue) }
                            val inner = Modifier.verticalScroll(scroll).let { if (wrap) it else it.horizontalScroll(rememberScrollState()) }
                            SelectionContainer {
                                Column(inner) {
                                    if (out.truncated) Text("… its end only", fontFamily = Mono, fontSize = 11.sp, color = Flame.Dim)
                                    Text(out.output, fontFamily = Mono, fontSize = 11.sp, color = Flame.Soft, softWrap = wrap)
                                }
                            }
                        }
                    }
                }
            }
        }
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

/** Asks before a session is deleted from the hub for good (ADR-0065). */
@Composable
fun DeleteDialog(name: String, dismiss: () -> Unit, delete: () -> Unit) {
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text("Delete “$name”?") },
        text = {
            Text(
                "Its conversation is removed from the hub for good, and its machine cannot send it back. " +
                    "Claude Code's own transcript on that machine stays, so `claude --resume` still works there."
            )
        },
        confirmButton = { TextButton(onClick = delete) { Text("Delete", color = MaterialTheme.colorScheme.error) } },
        dismissButton = { TextButton(onClick = dismiss) { Text("Cancel") } },
    )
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
private fun effortLabel(e: String): String = if (e == "xhigh") "Extra high" else e.replaceFirstChar { it.uppercase() }

private val EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

/** Picks a model and an effort for the session, as a sheet that echoes the commands it will
 *  send (ADR-0069); what is not changed is left as it is. The models are the aliases and the
 *  session's account's list ([choices], ADR-0093), then Claude Code's default; the efforts
 *  those the model takes. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ModelPicker(now: ModelInUse?, choices: List<ModelChoice>, dismiss: () -> Unit, pick: (String, String) -> Unit) {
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

/** Everything known about a session on one sheet (phase PHS-20261117-f22kxe item 19): what
 *  it is and where, what it runs on, what it has used, and what the hub holds of it. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AboutSheet(model: AgentsModel, v: OpenSession, s: SessionInfo, node: String, ended: Boolean, dismiss: () -> Unit, copyId: () -> Unit) {
    // Its usage by account, asked for each time the sheet opens (phase item 21).
    LaunchedEffect(s.nodeId, s.id) { model.loadUsageByAccount(s.nodeId, s.id) }
    var pickAccount by remember { mutableStateOf(false) }
    var editLabels by remember { mutableStateOf(false) }
    if (editLabels) {
        var text by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { editLabels = false },
            title = { Text("Labels") },
            text = {
                Column {
                    Text(
                        "key=value sets a label, -key takes one off; project=… groups it in Statistics. " +
                            "Now: " + s.labels.toSortedMap().entries.joinToString(" ") { "${it.key}=${it.value}" }.ifEmpty { "none" },
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(bottom = 8.dp),
                    )
                    OutlinedTextField(value = text, onValueChange = { text = it }, singleLine = true, placeholder = { Text("project=saarthi") })
                }
            },
            confirmButton = { TextButton(onClick = { if (model.setLabels(s, text)) editLabels = false }) { Text("Set") } },
            dismissButton = { TextButton(onClick = { editLabels = false }) { Text("Cancel") } },
        )
    }
    if (pickAccount) {
        AlertDialog(
            onDismissRequest = { pickAccount = false },
            title = { Text("Run under") },
            text = {
                Column {
                    Text(
                        if (ended) "It resumes under the account you pick."
                        else "Its next request goes under the account you pick, with no restart. That account writes the conversation to its cache once.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(bottom = 8.dp),
                    )
                    for (t in model.conn.claudeTokens) {
                        val now = t.name == s.claudeToken
                        TextButton(
                            onClick = { pickAccount = false; if (!now) model.switchAccount(s, t.name) },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(t.name + if (now) "  · now" else "", modifier = Modifier.fillMaxWidth())
                        }
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { pickAccount = false }) { Text("Cancel") } },
        )
    }
    ModalBottomSheet(onDismissRequest = dismiss) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
        ) {
            Text(s.title(), style = MaterialTheme.typography.titleLarge)
            @Composable
            fun section(name: String) = Text(
                name,
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(top = 18.dp, bottom = 4.dp),
            )
            @Composable
            fun row(label: String, value: String, onClick: (() -> Unit)? = null) {
                if (value.isBlank()) return
                Row(
                    Modifier
                        .fillMaxWidth()
                        .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
                        .padding(vertical = 4.dp),
                ) {
                    Text(label, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.width(120.dp))
                    Text(value, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                }
            }
            val days = java.time.format.DateTimeFormatter.ofPattern("d MMM yyyy, HH:mm")
            fun at(ms: Long) = days.format(java.time.Instant.ofEpochMilli(ms).atZone(java.time.ZoneId.systemDefault()))

            section("Session")
            row("Agent", "Claude Code")
            model.modelOf(s)?.let { m -> row("Model", listOf(m.label, effortLabel(m.effort)).filter { it.isNotEmpty() }.joinToString(" · ")) }
            row("Machine", listOfNotNull(node, s.profile.ifEmpty { null }?.let { "profile $it" }).joinToString(" · "))
            row("Folder", s.cwd)
            row("Repository", listOf(s.repo(), s.gitBranch.takeIf { it != "HEAD" }.orEmpty()).filter { it.isNotBlank() }.joinToString(" / "))
            row(
                "Started from",
                when {
                    s.spawned -> "the app (headless)"
                    s.wrapped -> "a terminal, under saarthi run"
                    else -> "a terminal, plain claude"
                },
            )
            // Moved to another of the hub's accounts (ADR-0086): a running session under one
            // from its next request, an ended one from its next resume.
            val movable = model.conn.claudeTokens.isNotEmpty() && (ended || s.claudeToken.isNotEmpty())
            row(
                "Account",
                s.claudeToken.ifEmpty { "the machine's own login" } + if (movable) "  (tap to move)" else "",
                onClick = if (movable) ({ pickAccount = true }) else null,
            )
            // Labels (ADR-0088): an app's, a rule's for its folder, or set here; `project`
            // groups it in Statistics.
            row(
                "Labels",
                s.labels.toSortedMap().entries.joinToString(" · ") { "${it.key}=${it.value}" }.ifEmpty { "none" } + "  (tap to change)",
                onClick = { editLabels = true },
            )
            row("Continues", s.parentId)
            row("Started", at(s.startedMs))
            s.endedMs?.let { row("Ended", at(it)) } ?: row("Status", if (ended) "ended" else "running")
            row("Session id", s.id + "  (tap to copy)", onClick = copyId)

            section("Usage")
            model.contextOf(s)?.takeIf { it.maxTokens > 0uL }?.let {
                row("Context", "${(it.usedTokens.toDouble() * 100 / it.maxTokens.toDouble()).roundToInt()}% · ${thousands(it.usedTokens)} of ${thousands(it.maxTokens)} tokens")
            }
            // By the accounts that served it (phase item 21): a switch midway shows as two.
            for (g in model.usageByAccount["${s.nodeId}/${s.id}"].orEmpty()) {
                row(
                    "Under ${g.key}",
                    "${thousands(g.input + g.cacheRead + g.cacheWrite)} in · ${thousands(g.output)} out · ${g.messages} messages",
                )
            }
            // A `<synthetic>` entry (Claude Code's own error notices) used nothing.
            val usage = v.usage.filterNot { it.model.startsWith("<") }
            if (usage.isEmpty()) row("Tokens", "none counted yet")
            for (u in usage) {
                row(
                    modelName(u.model),
                    "${thousands(u.inputTokens)} in · ${thousands(u.outputTokens)} out · ${thousands(u.cacheReadTokens)} cache read · " +
                        "${thousands(u.cacheWriteTokens)} cache write · ${u.messages} messages" +
                        (if (u.costUsd > 0.0) " · ${dollars(u.costUsd)}" else ""),
                )
            }
            val cost = usage.sumOf { it.costUsd }
            if (usage.size > 1 && cost > 0.0) row("Total", dollars(cost))
            model.queueOf(s).size.takeIf { it > 0 }?.let { row("Queued", "$it prompts waiting for the turn to end") }
            Text(
                "Counted once per message by the daemon, subagents included; the cost is an estimate from list prices.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 4.dp),
            )

            section("On the hub")
            val about = model.about
            if (about == null) row("Stored", "…")
            else {
                row("Stored", "${thousands(about.events)} events · ${bytes(about.bytes)} · ${thousands(about.transcriptLines)} transcript lines")
                if (about.firstMs > 0) row("Between", "${at(about.firstMs)} and ${at(about.lastMs)}")
            }
        }
    }
}

/** A size as people read it: "812 KB", "12.4 MB". */
private fun bytes(n: ULong): String {
    val b = n.toDouble()
    return when {
        b < 1024 -> "${n} B"
        b < 1024 * 1024 -> "${(b / 1024).roundToInt()} KB"
        b < 1024.0 * 1024 * 1024 -> "%.1f MB".format(b / 1024 / 1024)
        else -> "%.2f GB".format(b / 1024 / 1024 / 1024)
    }
}
