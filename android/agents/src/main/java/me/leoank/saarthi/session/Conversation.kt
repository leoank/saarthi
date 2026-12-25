package me.leoank.saarthi

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import uniffi.saarthi_core.ConversationView
import uniffi.saarthi_core.Found
import uniffi.saarthi_core.Item
import uniffi.saarthi_core.Role
import uniffi.saarthi_core.Row
import uniffi.saarthi_core.RowKind
import uniffi.saarthi_core.SessionInfo

/** A row's item, with a tool call's result attached to it. */
internal data class Entry(val item: Item, val result: Item?)

/** The rows of an open session's view, fetched a page at a time as the list asks for them;
 *  made again whenever the view changes ([OpenSession.version]). */
private class RowsWindow(private val view: ConversationView, val size: Int) {
    private val pages = HashMap<Int, List<Row>>()

    operator fun get(i: Int): Row {
        val p = i / PAGE
        return pages.getOrPut(p) { view.rows((p * PAGE).toUInt(), PAGE.toUInt()) }[i - p * PAGE]
    }

    fun getOrNull(i: Int): Row? = if (i in 0 until size) get(i) else null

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
) {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // Every row, from the session's view in the core (ADR-0083): a finished turn folds under
    // its header unless opened (phase PHS-20261117-f22kxe item 1), the running one stays open,
    // and each row's key stays with it as older pages come in above, so the list keeps its
    // place. The list is lazy: only the rows on screen are fetched and composed.
    val version = v.version
    val rows = remember(version) { RowsWindow(v.view, v.rows) }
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
            items(rows.size, key = { i -> rows[i].key }) { i ->
                val row = rows[i]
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
