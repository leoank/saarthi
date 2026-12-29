package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import kotlin.math.floor
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.saarthi_core.CommandInfo
import uniffi.saarthi_core.CommandList
import uniffi.saarthi_core.CommandOf
import uniffi.saarthi_core.commandMenu
import uniffi.saarthi_core.commandPicked
import uniffi.saarthi_core.commandTyped

/** The menu at a `/` in a session's box (ADR-0119). When it is there, its order and what a picked one puts into the box are the core's to say;
 *  here is when the session is asked, and what a touch closes. */
internal class SlashMenu(
    private val typed: (String) -> String? = ::commandTyped,
    private val menu: (List<CommandInfo>, String) -> List<CommandInfo> = ::commandMenu,
    private val picked: (CommandInfo) -> String = ::commandPicked,
    private val beside: CoroutineDispatcher = Dispatchers.Default,
) {
    /** Its lines, none where no name has what is typed; null while there is no menu, and still those that it had while it goes. */
    var lines by mutableStateOf<List<CommandInfo>?>(null)
        private set
    var open by mutableStateOf(false)
        private set
    /** What words come after the name that stands on the line, until there are some. */
    var hint by mutableStateOf<Pair<String, String>?>(null)
        private set
    /** Somebody has begun to write there: a `/` that was kept from before brings no menu by itself. A phone that is folded takes the cursor away,
     *  and not the menu. */
    private var begun by mutableStateOf(false)
    /** Closed by hand, until another `/` begins a prompt. */
    private var shut by mutableStateOf(false)
    /** What the last picked one put on the line: with that there it is done. */
    private var put by mutableStateOf<String?>(null)
    val list = LazyListState()
    val pane = Raises { if (open) lines?.size?.coerceAtLeast(1) ?: 0 else 0 }

    fun begins() { begun = true }
    fun shut() { shut = true }

    fun pick(c: CommandInfo): String = picked(c).also {
        put = it
        hint = if (c.hint.isEmpty()) null else it to c.hint
    }

    /** Follows what is typed as long as it runs. The session is asked each time that the menu is to open, and it opens once, with its lines;
     *  [ask] has nothing where there is no list, and then there is no menu. */
    suspend fun run(text: () -> String, may: () -> Boolean, frame: suspend () -> Unit = { withFrameNanos { } }, ask: suspend () -> CommandList?) {
        snapshotFlow {
            if (typed(text()) == null) null else begun && !shut && put != text() && may()
        }.collectLatest { wanted ->
            if (wanted == null) {
                shut = false
                // Typed whole, and not picked.
                val now = text()
                if (hint?.first != now) hint = lines?.firstOrNull { it.hint.isNotEmpty() && picked(it) == now }?.let { now to it.hint }
            }
            if (wanted != true) { open = false; return@collectLatest }
            val all = ask()?.commands?.ifEmpty { null } ?: return@collectLatest
            snapshotFlow(text).collectLatest { now ->
                if (typed(now) == null) return@collectLatest
                val found = withContext(beside) { menu(all, now) }
                if (found != lines) { lines = found; list.requestScrollToItem(0) }
                // It moves once its lines are there.
                if (!open) { frame(); open = true }
            }
        }
    }

    /** It is down: what it had goes. */
    fun rests() { if (!open) lines = null }
}

/** Keeps [menu] by what is typed, and lets *back* close it. */
@Composable
internal fun Follows(menu: SlashMenu, text: () -> String, may: Boolean, ask: suspend () -> CommandList?) {
    val can by rememberUpdatedState(may)
    val asks by rememberUpdatedState(ask)
    LaunchedEffect(menu) { coroutineScope { launch { menu.pane.run(menu::rests) }; menu.run(text, { can }) { asks() } } }
    BackHandler(menu.open) { menu.shut() }
}

/** The first touch beside the menu closes it and does nothing else; the words and the keyboard stay. */
internal fun Modifier.shuts(menu: SlashMenu): Modifier = pointerInput(menu) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial).let { if (!menu.open) return@awaitEachGesture; it.consume() }
        menu.shut()
        while (awaitPointerEvent(PointerEventPass.Initial).changes.onEach { it.consume() }.any { it.pressed }) Unit
    }
}

/** The menu over the [line] that one writes on, which stays where it is as the pane's border goes up. */
@Composable
internal fun SlashOver(menu: SlashMenu?, may: Boolean, pick: (String) -> Unit, line: @Composable () -> Unit) {
    val ground = paint.ground
    Layout({
        // What lies under the line is not seen, and takes no touch there.
        Box(Modifier.background(ground).pointerInput(Unit) {}) { line() }
        if (menu != null) Slashes(menu, pick)
    }) { all, c ->
        val under = all[0].measure(c.copy(minHeight = 0))
        val row = (ROW * density * grown()).roundToInt()
        // Half a line more than there are whole ones says that it goes on; and some of the talk stays, unless there is no room for both.
        val left = c.maxHeight - under.height
        val room = if (menu == null || !may) 0 else roomFor(left - (TALK * density).roundToInt(), row).takeIf { it > row } ?: roomFor(left, row)
        menu?.pane?.fits(room, row)
        val over = all.getOrNull(1)?.measure(Constraints.fixed(c.maxWidth, room))
        layout(c.maxWidth, room + under.height) {
            over?.place(0, 0)
            under.placeWithLayer(0, menu?.pane?.up() ?: 0, zIndex = 1f)
        }
    }
}

/** How high the menu may be in so much height: up to four lines and a half, always half a one. */
internal fun roomFor(height: Int, row: Int): Int = if (height < row * 1.5f) (if (height >= row) row else 0) else ((floor(height.toFloat() / row - 0.5f).coerceAtMost(4f) + 0.5f) * row).roundToInt()

@Composable
private fun Slashes(menu: SlashMenu, pick: (String) -> Unit) {
    val p = paint
    val lines = menu.lines
    LazyColumn(Modifier.fillMaxSize().there { menu.open }, state = menu.list) {
        if (lines?.isEmpty() == true) item { Lines(Modifier.fillMaxWidth(), foot = 21.dp, hang = true) { Line(Modifier.step(31.dp)) { Words("No command has that in its name.", color = p.textDim) } } }
        // Without a key: two may be called the same, and a list ends the app over that.
        items(lines.orEmpty()) { c -> Command(c) { pick(menu.pick(c)) } }
    }
}

@Composable
private fun Command(c: CommandInfo, pick: () -> Unit) = Lines(Modifier.press("Put it on the line", onClick = pick), foot = if (c.description.isEmpty()) 31.dp else 11.dp, hang = true) {
    val p = paint
    val whose = when (c.of) {
        CommandOf.PROJECT -> "project"
        CommandOf.PERSON -> "yours"
        CommandOf.EXTENSION -> "extension"
        CommandOf.SERVER -> "server"
        CommandOf.AGENT -> ""
    }
    Line(Modifier.step(21.dp), end = if (whose.isEmpty()) null else ({ Words(whose, color = p.textDim) })) { Words("/" + c.name, strong = true) }
    if (c.description.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(c.description, color = p.textSoft) }
}

/** A command's height, and the one line of the talk that is still there over the menu, in dp. */
private const val ROW = 52
private const val TALK = 20
