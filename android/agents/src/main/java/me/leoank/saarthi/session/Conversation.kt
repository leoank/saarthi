package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.withFrameNanos
import kotlinx.coroutines.flow.collectLatest
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import uniffi.saarthi_core.Agent
import uniffi.saarthi_core.ConversationView
import uniffi.saarthi_core.Found
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.Row
import uniffi.saarthi_core.RowKind
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.Thread
import uniffi.saarthi_core.ToolKind
import uniffi.saarthi_core.agentWorks
import uniffi.saarthi_core.isEditTool

/** The rows of an open session's view, fetched a page at a time as the list asks for them;
 *  made again whenever the view changes ([OpenSession.version]). */
private class RowsWindow(private val view: ConversationView, val size: Int, private val fresh: () -> Boolean) {
    private val pages = HashMap<Int, List<Row>>()

    /** Null outside, and for what was not asked for before the view changed: a list may be measured between that change
     *  and its next composition, and another row in this one's place would have its key a second time, which ends the app. */
    fun getOrNull(i: Int): Row? {
        val p = i / PAGE
        if (i !in 0 until size) return null
        return (pages[p] ?: if (fresh()) view.rows((p * PAGE).toUInt(), PAGE.toUInt()).also { pages[p] = it } else null)?.getOrNull(i - p * PAGE)
    }

    private companion object { const val PAGE = 64 }
}

@Composable
internal fun Conversation(
    model: AgentsModel,
    v: OpenSession,
    s: SessionInfo,
    modifier: Modifier,
    edit: (String) -> Unit,
    find: String? = null,
    findAt: Int? = null,
    found: (Int) -> Unit = {},
    reading: Reading,
    /** Goes to a stretch's steps where they stand beside; null, and it opens in its place. */
    beside: ((ULong) -> Unit)? = null,
    /** Shows the steps, from the turn on that starts there; null while they stand beside. */
    steps: ((ULong) -> Unit)?,
    /** The agent whose conversation it is, in which nobody but Claude writes. */
    agent: Agent? = null,
    /** Something lies over it, whose place in its own talk the page's border shows. */
    under: Boolean = false,
    /** How far the pane at its foot has risen over it, in pixels. */
    up: () -> Int = { 0 },
) {
    val scope = rememberCoroutineScope()
    // Every row, from the session's view in the core (ADR-0083): a finished turn folds under
    // its header unless opened (phase PHS-20261117-f22kxe item 1), the running one stays open,
    // and each row's key stays with it as older pages come in above, so the list keeps its
    // place. The list is lazy: only the rows on screen are fetched and composed.
    val version = v.version
    val rows = remember(version) { RowsWindow(v.view, v.rows) { v.version == version } }
    val sent = v.sending
    // It begins at its end, and what is over that comes above it.
    val list = rememberLazyListState((rows.size + sent.size - 1).coerceAtLeast(0))
    val waiting = if (v.agent.isEmpty()) model.pendingFor(s) else emptyList()
    val ended = model.conn.sessions.none { it.nodeId == s.nodeId && it.id == s.id }
    val working = !ended && waiting.isEmpty() && if (v.agent.isEmpty()) s.busy else agent != null && agentWorks(agent.state)
    // Follow new items while the person stays at the end. Any scroll that is not ours decides otherwise, by a
    // finger, a wheel or a screen reader: once it settles, follow again if it ended at the bottom, else stop
    // until they come back down or go to the end; and so does opening something in it.
    val following = remember { Following() }
    var ours by remember { mutableIntStateOf(0) }
    suspend fun move(how: suspend () -> Unit) {
        ours++
        try { how() } finally { ours-- }
    }
    LaunchedEffect(list) {
        snapshotFlow { Triple(list.isScrollInProgress, ours > 0, !list.canScrollForward) }.collect { (scrolls, byUs, atEnd) -> following.saw(scrolls, byUs, atEnd) }
    }
    val refused = if (v.agent.isEmpty() && !ended) model.refused(s) else null
    val count = rows.size + sent.size + if (refused != null) 1 else 0
    // While searching, the match shown holds the view, not the end.
    val searching = (find?.trim()?.length ?: 0) >= 2
    // Again when the room for it changes, as with the keyboard or a taller pane under it: the end
    // stays in sight. Never under a finger: what arrives while the person drags would pull the
    // page back from under it.
    suspend fun follow() {
        val held = list.isScrollInProgress && ours == 0
        if (rows.size + sent.size > 0 && following.on && !held && !searching) move { list.scrollToItem(rows.size + sent.size - 1, Int.MAX_VALUE) }
    }
    // What came is gone to in the very measure in which it is laid, and not in a second one after it.
    val laid = remember { intArrayOf(count, version) }
    SideEffect {
        if (laid[0] == count && laid[1] == version) return@SideEffect
        laid[0] = count
        laid[1] = version
        if (rows.size + sent.size > 0 && following.on && !searching && !(list.isScrollInProgress && ours == 0)) list.requestScrollToItem(rows.size + sent.size - 1, Int.MAX_VALUE)
    }
    // Asked beside the page: it is another in each frame of the keyboard.
    val follows by rememberUpdatedState<suspend () -> Unit> { follow() }
    LaunchedEffect(list) { snapshotFlow { list.layoutInfo.viewportSize.height }.collectLatest { follows() } }
    // And when what is there grows, as a photo does once it is read.
    LaunchedEffect(list) { snapshotFlow { list.canScrollForward }.collectLatest { if (it) follows() } }
    // What is gone to stands under the line that keeps the last prompt at the head.
    val overHead = with(LocalDensity.current) { (TURN * grown).roundToPx() }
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
        if (v.view.rowOf(found.index) == null) model.reveal(v, found.index)
        following.on = false
        v.view.rowOf(found.index)?.let { move { list.animateScrollToItem(it.toInt(), -overHead) } }
    }
    // Older pages: near the top, the next comes in; a search brings them all, so it finds
    // what was said before the session opened.
    val nearTop by remember { derivedStateOf { list.firstVisibleItemIndex <= 2 } }
    LaunchedEffect(nearTop, v.olderMore, v.olderLoading, query.length >= 2, rows.size == 0) {
        if ((nearTop || query.length >= 2) && rows.size > 0 && v.olderMore && !v.olderLoading) model.loadOlder(v)
    }
    // Where every turn begins, asked for at once and without the rows. The first may have none of its prompt,
    // which is on an older page.
    val turns = remember(version) { v.view.turnRows() }
    // The person's prompts, for the minimap at the edge; one that was typed during a turn began none.
    val prompts = remember(version) { v.view.prompts().map { it.row.toInt() to it.text } }
    val inView by remember {
        derivedStateOf { list.layoutInfo.visibleItemsInfo.let { v -> if (v.isEmpty()) IntRange.EMPTY else v.first().index..v.last().index } }
    }
    // What stands under the conversation says whose steps they are, and has the way to its end.
    LaunchedEffect(version) { snapshotFlow { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index }.collect { foot -> reading.turn = rows.getOrNull((foot ?: rows.size).coerceAtMost(rows.size - 1))?.turnStart } }
    // The ways through the talk: to where a turn begins, the one that is read first, and on from there
    // when it is touched again before the page has come to rest.
    var aim by remember { mutableStateOf<Int?>(null) }
    LaunchedEffect(version) {
        fun go(to: Int?) {
            following.on = to == null
            aim = to
            scope.launch {
                move { if (to != null) list.animateScrollToItem(to) else list.animateScrollToItem(rows.size + sent.size - 1, Int.MAX_VALUE) }
                aim = null
            }
        }
        val ways = Ways(
            before = {
                val from = aim ?: (list.firstVisibleItemIndex + if (list.firstVisibleItemScrollOffset > 0) 1 else 0)
                go(turns.lastOrNull { it.row.toInt() < from }?.row?.toInt() ?: 0)
            },
            next = {
                val from = aim ?: list.firstVisibleItemIndex
                go(turns.firstOrNull { it.row.toInt() > from }?.row?.toInt())
            },
            end = { go(null) },
        )
        // It is not away from its end for the one frame in which that is gone to again.
        snapshotFlow { list.canScrollForward && rows.size > 0 }.collectLatest { away -> if (away) withFrameNanos { }; reading.ways = if (away) ways else null }
    }
    // The place in the conversation is the lit leaf in the page's upper border, read as it is drawn.
    val whereabouts = LocalWhereabouts.current
    DisposableEffect(list, whereabouts, under) {
        val at: () -> Float = {
            val info = list.layoutInfo
            val last = info.visibleItemsInfo.lastOrNull()
            if (last == null || !list.canScrollForward) 1f
            else if (!list.canScrollBackward) 0f
            // How far down the rows the screen's end is, the last one in part.
            else ((last.index + (info.viewportEndOffset - last.offset).toFloat() / last.size.coerceAtLeast(1)) / info.totalItemsCount)
        }
        if (!under) whereabouts.at = at
        onDispose { if (whereabouts.at === at) whereabouts.at = null }
    }
    // The calls that stood in the pane: from there each goes up into the talk.
    val inPane = remember(v) { mutableSetOf<Any>() }
    val p = paint
    // It goes up with the pane, and is not laid anew: as far as it has no room left under its end.
    val goes = Modifier.graphicsLayer {
        val by = up()
        if (by > 0) {
            val last = list.layoutInfo.visibleItemsInfo.lastOrNull()
            val left = if (last == null || list.canScrollForward) 0 else (list.layoutInfo.viewportEndOffset - last.offset - last.size - list.layoutInfo.afterContentPadding).coerceAtLeast(0)
            translationY = -(by - left).coerceAtLeast(0).toFloat()
            clip = true
            shape = FromHead(-translationY)
        }
    }
    Box(modifier.fillMaxSize().then(goes)) {
        if (rows.size == 0 && sent.isEmpty() && waiting.isEmpty() && !working) {
            Lines { Line(Modifier.step(31.dp)) { Words("Nothing here yet. The conversation appears as its transcript is written.", color = p.textDim, lines = 3) } }
        }
        // A long press selects text to copy, as in any other app.
        CompositionLocalProvider(LocalOpened provides { following.on = false }, LocalFind provides if (searching) query else "", LocalPhotos provides model.photoDir(s)) {
        SelectionContainer {
        LazyColumn(
            state = list,
            // The first line on 144 of the page.
            contentPadding = PaddingValues(bottom = 12.dp),
            modifier = Modifier.fillMaxSize().grows(foot = true) { list.canScrollBackward },
        ) {
            val line: @Composable (Int, String?) -> Unit = { i, prompt ->
                val row = rows.getOrNull(i)
                // Its prompt is on it once that has left at the top, where the line stays.
                val left by remember(i) { derivedStateOf { list.firstVisibleItemIndex > i + 1 || list.firstVisibleItemIndex == i + 1 && list.firstVisibleItemScrollOffset > 0 && list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == i + 1 }?.let { it.offset + it.size < overHead + 8 } == true } }
                if (row != null) TurnLine(row.steps!!, part = i == 0 && prompt == null && v.olderMore, prompt?.takeIf { left }, clockTime(row.item.timeMs), back = { following.on = false; scope.launch { move { list.animateScrollToItem(i) } } }, open = steps?.let { { it(row.turnStart) } })
            }
            val row: @Composable (Int) -> Unit = row@{ i ->
                val row = rows.getOrNull(i) ?: return@row
                val gap = airOver(rows.getOrNull(i - 1), row)
                Box(if (rows.getOrNull(i + 1)?.kind == RowKind.HEADER) Modifier.padding(bottom = 24.dp) else Modifier) { when (row.kind) {
                    RowKind.HEADER -> Unit
                    RowKind.STEPS -> Stretch(row.steps!!, only = remember(version) { v.view.countSteps(row.turnStart) } == row.steps, row.open && beside == null, gap) {
                        if (beside != null) beside(row.item.seq) else {
                            following.on = false
                            model.setTurnOpen(v, row.item.seq, !row.open)
                        }
                    }
                    RowKind.LIKE -> LikeLine(remember(row.like, version) { row.like.mapNotNull { v.view.item(it.item) } }, s.cwd, row.open, gap, over = true, under = row.thread == Thread.ON) {
                        following.on = false
                        model.openLike(v, row.like[0].key, !row.open)
                    }
                    // The call that is open stands in the pane under the conversation, as what it does
                    // or asks, and not in both; here once it has a result.
                    RowKind.SHOWN -> if (i == rows.size - 1 && (working || waiting.isNotEmpty()) && inPane(row)) SideEffect { inPane += row.key } else Column(Modifier.lifted(row.key in inPane)) {
                        // The first row's time is with its prompt, unless it was another day; a
                        // reply's stands under it.
                        // Its turn's line may say it already.
                        val time = row.captionMs?.let(::whenLabel)?.takeIf { ' ' in it || i > 1 && row.item.role == Role.USER && remember(version) { v.view.countSteps(row.turnStart) }.steps >= 2u }
                        if (time != null) Lines { Line(Modifier.step(if (rows.getOrNull(i - 1)?.kind == RowKind.HEADER) 27.dp else 43.dp)) { Words(time, color = p.textDim) } }
                        // The match shown lies on `surface`; its words, and every other match's, are
                        // marked in the text.
                        val marked = current != null && row.item.seq == current
                        Box(if (marked) Modifier.wash(p.surface) else Modifier) {
                            ConversationRow(row.item, s.cwd, if (time != null) 23.dp else gap, row.thread, delivered = row.item.role == Role.USER && row.item.text in v.delivered, edit = edit)
                        }
                    }
                } }
            }
            // In the order they are, each turn's line and then its rows.
            for ((k, turn) in turns.withIndex()) {
                val at = turn.row.toInt()
                val end = turns.getOrNull(k + 1)?.row?.toInt() ?: rows.size
                // It holds a place also while its row is not known: a list that is sent somewhere meanwhile ends the app over a header
                // in which nothing is.
                stickyHeader(key = turn.key, contentType = "line") { Box(Modifier.fillMaxWidth()) { line(at, turn.prompt) } }
                items(end - at - 1, key = { i -> rows.getOrNull(at + 1 + i)?.key ?: "not here ${at + 1 + i}" }) { i -> row(at + 1 + i) }
            }
            // Its last turn was refused at a quota: how it can go on.
            if (refused != null && !working && sent.isEmpty()) item(key = "go on") { GoOn(model, s, refused, remember(version) { v.view.stoppedPrompt() }) }
            itemsIndexed(sent, key = { _, x -> "sent" + x.timeMs }) { i, x ->
                // From the line it was written on, if that was just now.
                Box(Modifier.lifted(System.currentTimeMillis() - x.timeMs < 1000)) { SentTurn(x, if (i == 0 && rows.size == 0) 15.dp else 43.dp) }
            }
        }
        }
        }
        // An older page coming in: over the list, so its rows keep their places.
        if (v.olderLoading) Over(Modifier.align(Alignment.TopCenter)) { Words("earlier lines are coming", color = p.textDim) }
        if (prompts.size >= 3 && (list.canScrollBackward || list.canScrollForward)) {
            PromptMap(
                prompts,
                { inView },
                jump = { row -> following.on = false; scope.launch { move { list.animateScrollToItem(row - 1) } } },
                modifier = Modifier.align(Alignment.CenterEnd).fillMaxHeight().padding(vertical = 56.dp),
            )
        }
    }
}

/** What went up over the page's head is not seen there. */
private data class FromHead(val gone: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density) = Outline.Rectangle(Rect(0f, gone, size.width, size.height))
}

/** A quiet line at the head of the conversation, on the page's own ground. */
@Composable
private fun Over(modifier: Modifier, words: @Composable () -> Unit) =
    Lines(modifier.background(paint.ground), foot = 15.dp) { Line(Modifier.step(25.dp)) { words() } }

/** Whether a row is a call without a result that a line of the pane says whole: a question, or
 *  anything but an edit or a script, which show what they change while they run. */
private fun inPane(row: Row): Boolean =
    row.item.role == Role.TOOL && row.item.kind != ToolKind.AGENT && row.item.result == null && !isEditTool(row.item.kind) && (row.item.kind == ToolKind.ASK || row.item.detail?.contains('\n') != true)

/** From the last baseline of the row before to this one's first, less the row's own foot: calls
 *  belong together, a prompt and a reply stand alone. */
private fun airOver(before: Row?, row: Row): Dp = when {
    before == null -> 15.dp
    // Under its turn's line.
    before.kind == RowKind.HEADER -> 31.dp
    // On the line down a stretch.
    row.thread != Thread.OUT -> STEP
    // A step has its own air to the next one.
    isStep(row) && isStep(before) -> 21.dp
    before.kind == RowKind.STEPS || isStep(row) || row.kind == RowKind.STEPS -> 31.dp
    // A step has more air under it than another row.
    isStep(before) -> if (row.item.role == Role.THINKING) 21.dp else 37.dp
    else -> 43.dp
}

private fun isStep(row: Row): Boolean = row.kind == RowKind.SHOWN && row.item.role == Role.TOOL && row.item.kind != ToolKind.ASK

/** The person's prompts as ticks down the right edge, those on screen bright: a touch or a
 *  drag shows the nearest prompt beside it, and letting go scrolls there. */
@Composable
private fun PromptMap(prompts: List<Pair<Int, String>>, inView: () -> IntRange, jump: (Int) -> Unit, modifier: Modifier) {
    var touched by remember { mutableStateOf<Int?>(null) }
    val p = paint
    val bright = p.textSoft
    val dim = p.ruleStrong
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
                    val seen = inView()
                    prompts.forEachIndexed { k, (row, _) ->
                        val y = size.height * at(k)
                        val lit = row in seen
                        drawLine(
                            if (lit) bright else dim,
                            start = Offset(size.width - 16.dp.toPx(), y),
                            end = Offset(size.width - 4.dp.toPx(), y),
                            strokeWidth = 1.5.dp.toPx(),
                        )
                    }
                },
        )
        touched?.let { k ->
            Words(
                prompts.getOrNull(k)?.second.orEmpty(),
                Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = (-24).dp, y = (height * at(k) - 18.dp).coerceAtLeast(0.dp))
                    .widthIn(max = 220.dp)
                    .background(p.surface)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                color = p.textSoft,
                lines = 2,
            )
        }
    }
}
