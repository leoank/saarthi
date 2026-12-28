package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.State
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.layout.Layout
import androidx.compose.runtime.rememberUpdatedState

/** What a place is for: the words of the area over the tabs, and the sheet that rises from it. [key]
 *  tells one from another, [deep] is how far from its tab the place is, and [note] says at the line's
 *  right end where it would be done. What is not [enabled] is dim and does not open. */
class Deed(
    val key: String,
    val words: Pane,
    val label: String,
    val deep: Int = 0,
    val enabled: Boolean = true,
    val note: @Composable () -> Unit = {},
    val body: @Composable ColumnScope.(Rising) -> Unit,
)

/** What a sheet's content is given: where the person writes, focused once it stands open by a tap,
 *  and how it is let down. */
class Rising(val focus: FocusRequester, val close: () -> Unit)

/** Where the leaf in the tabs is, in tabs: by it the garland is on its way along the border, and the words of the area over the tabs go the
 *  same way, by [look]. */
class Passing(tab: Int) {
    val way = Way(tab.toFloat(), Tokens.Motion.Page, 0.002f, "leaf")

    /** How strong a tab's words are, 0 to 1, and how far beside their place, in the way they go. */
    fun look(tab: Int): Pair<Float, Float> = Pair(seen(tab, way.at, way.speed), tab - way.at)
}

/** How far the words go. */
private val WAY = 24.dp

/** A page and, under it over the tabs, the area that carries what the place is for (docs/design, *The
 *  area over the tabs*). There is one area: its border and its ground stay while the tabs change, and
 *  the words in it pass. [deeds] has one for each tab, or null where the place has its own: a session,
 *  whose prompt is there, or a shell. It steps aside while something else on the page is written in.
 *  [opened] is what it is open for, kept by the caller, as the page is built anew when the phone is folded. While it is
 *  open [notices] are over it, at the head: what a page says at its foot lies under it, that a start was refused too. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Area(deeds: List<Deed?>, tab: Int, passing: Passing, opened: MutableState<String?>, notices: SnackbarHostState, content: @Composable () -> Unit) {
    val deed = deeds[tab]
    val here = "$tab/${deed?.key}"
    val open = opened.value == here
    LaunchedEffect(here) { if (!open) opened.value = null }
    val typing = WindowInsets.isImeVisible
    val there = deed != null && (open || !typing)
    // The keyboard of what is written in the sheet is none of the page's under it: that is not laid out anew in each frame in which it comes.
    val ours = remember { booleanArrayOf(false) }
    ours[0] = open || ours[0] && typing
    Box(Modifier.fillMaxSize()) {
        // What lies behind the open sheet is behind it for a screen reader too.
        val room = remember { arrayOfNulls<Constraints>(1) }
        Box(Modifier.fillMaxSize().then(if (deed != null && !ours[0]) Modifier.imePadding() else Modifier).padding(bottom = if (there) RISING * grown else 0.dp).layout { m, c ->
            if (!ours[0] || !typing) room[0] = c
            val p = m.measure(room[0] ?: c)
            layout(c.maxWidth, c.maxHeight) { p.place(0, 0) }
        }.then(if (open) Modifier.clearAndSetSemantics {} else Modifier)) { content() }
        // Once it was there it stays, and only its place is taken from it where a page has its own.
        val had = remember { booleanArrayOf(false) }
        if (there) had[0] = true
        if (had[0]) Box(Modifier.matchParentSize().imePadding().layout { m, c -> val p = m.measure(c); layout(p.width, p.height) { if (there) p.place(0, 0) } }) {
            Edge(deeds, tab, passing, there, open) { opened.value = if (it) here else null }
        }
        if (open) Notices(notices, Modifier.align(Alignment.TopCenter))
    }
}

/** The area itself: the edge of the sheet that lies closed at the foot of the page and is drawn up
 *  from there. A tap on it or a drag upwards brings the rest, the edge under the finger; a drag down, a
 *  tap beside it or back lets it down again. What the sheets of the tabs hold is made while nothing moves, and stays. */
@Composable
private fun BoxScope.Edge(now: List<Deed?>, tab: Int, passing: Passing, there: Boolean, open: Boolean, onOpen: (Boolean) -> Unit) {
    val p = paint
    val s = shapes()
    val one = LocalDensity.current.density
    val closed = with(LocalDensity.current) { (RISING * grown).roundToPx() }
    // Where a page has its own, what the area holds stays as it was: one comes back to it.
    val deeds = remember { arrayOfNulls<Deed>(now.size) }
    now.forEachIndexed { i, d -> if (d != null) deeds[i] = d }
    val ready = deeds[tab]?.enabled == true
    // How high what the sheet holds is, under its line.
    var high by remember { mutableIntStateOf(0) }
    // How many pixels more than the line show.
    val up = remember { Way(0f, Tokens.Motion.Sheet, name = "area") }
    var dragged by remember { mutableStateOf(false) }
    fun most() = high.toFloat()
    // Read only where it is drawn: the sheet is not composed again in each frame of its way.
    val far = remember { { if (high <= 0) 0f else (up.at / high).coerceIn(0f, 1f) } }
    val opens by rememberUpdatedState(open)
    val on by rememberUpdatedState(tab)
    up.Runs()
    BackHandler(enabled = open) { onOpen(false) }
    val lifted by remember { derivedStateOf { up.at > 0f } }
    val shows = open || dragged || lifted
    // The tab it was opened on: its content goes down with it when another is chosen meanwhile.
    val of = remember { intArrayOf(tab) }
    if (!shows) of[0] = tab
    // What the sheets hold, as far as they were made.
    fun id(w: Int) = deeds[w]?.takeIf { it.enabled }?.let { "$w/${it.key}" }
    val made = remember { mutableStateListOf<String>() }
    if (shows) id(of[0])?.let { if (it !in made) made += it }
    val next = (listOf(tab) + deeds.indices).firstNotNullOfOrNull { w -> id(w)?.takeIf { it !in made } }
    LaunchedEffect(next) { if (next != null) Stir.meanwhile { if (next !in made) made += next } }
    // A tap is for writing; a drag may be for a look only.
    var write by remember { mutableStateOf(false) }
    // As its border comes down, or up, from another place's.
    val brim = LocalBrim.current
    val rise = rememberRise("edge")
    rise.line.Runs()
    // It comes back from where another pane's border stands by then.
    SideEffect { if (!there) rise.leave() }
    val latest by rememberUpdatedState(onOpen)
    val rising = remember { deeds.map { Rising(FocusRequester()) { latest(false) } } }
    val away = LocalFocusManager.current
    LaunchedEffect(open) {
        if (!open) away.clearFocus()
        else if (write) {
            // The keyboard comes once the sheet stands.
            withFrameNanos { }
            withFrameNanos { }
            Stir.still(0)
            runCatching { rising[of[0]].focus.requestFocus() }
        }
        write = false
    }
    if (shows) Box(
        Modifier.matchParentSize().drawBehind { drawRect(p.ground.copy(alpha = 0.72f * far())) }
            .then(if (open) Modifier.clickable(remember { MutableInteractionSource() }, indication = null, onClickLabel = "Close it") { onOpen(false) } else Modifier),
    )
    // What is not up yet is under the page's foot, not over it.
    Box(Modifier.matchParentSize().clipToBounds()) {
        Column(
            Modifier
                .fillMaxWidth()
                .layout { m, c ->
                    val sheet = m.measure(c.copy(minHeight = 0, maxHeight = (c.maxHeight - 32.dp.roundToPx()).coerceAtLeast(closed)))
                    layout(c.maxWidth, c.maxHeight) {
                        // It follows its own height too: a longer prompt, the keyboard.
                        if (!dragged && !up.held && !(opens && most() == 0f)) up.go(if (opens) most() else 0f)
                        val y = c.maxHeight - closed
                        val off = coordinates?.let { rise.placed(it.positionInRoot().y + y + RIM.toPx(), brim, null, null) } ?: 0f
                        sheet.place(0, y + off.roundToInt() - up.at.coerceAtMost(most()).roundToInt())
                    }
                }
                .drawWithCache {
                    val n = leaves(size.width.toDp())
                    // Closed it lies close over the page's own border, and is the quieter of the two.
                    val q = p.copy(leaves = p.leaves.map { lerp(p.ground, it, 0.4f) }, corner = lerp(p.ground, p.corner, 0.4f), ruleStrong = lerp(p.ground, p.ruleStrong, 0.4f))
                    val quiet = strip(s, q, RIM.toPx(), n, down = true)
                    val upper = strip(s, p, RIM.toPx(), n, down = true)
                    onDrawBehind {
                        drawRect(p.shade)
                        drawRect(p.ground, Offset(0f, RIM.toPx()), size.copy(height = size.height + (-rise.off).coerceAtLeast(0f)))
                        with(quiet) { draw(RIM.toPx()) }
                        with(upper) { draw(RIM.toPx(), strength = far()) }
                    }
                }
                .catches(up)
                .draggable(
                    rememberDraggableState { d -> up.hold((up.at - d).coerceIn(0f, most().let { if (it > 0f) it else Float.MAX_VALUE })) },
                    Orientation.Vertical,
                    enabled = ready || open,
                    onDragStarted = { dragged = true; up.hold() },
                    onDragStopped = { speed ->
                        val fast = 900 * one
                        val on = if (speed < -fast) true else if (speed > fast) false else up.at > most() * if (open) 0.7f else 0.3f
                        // On from here as fast as the finger was.
                        up.go(if (on) most() else 0f, -speed)
                        onOpen(on)
                        dragged = false
                    },
                ),
        ) {
            Box(
                Modifier.height(RISING * grown).fillMaxWidth()
                    .press(if (open) "Close it" else deeds[tab]?.label, enabled = ready || open) { if (open) onOpen(false) else { onOpen(true); write = true } },
            ) {
                Box(Modifier.held(rise)) {
                    Lines { Line(Modifier.step(47.dp), sign = { Glyph("down", if (ready) p.text else p.textDim, Modifier.graphicsLayer { rotationZ = 180f * (1 - far()) }) }) { Words("") } }
                    deeds.forEachIndexed { w, d ->
                        if (d != null) Box(Modifier.graphicsLayer { val (strong, beside) = passing.look(w); alpha = strong; translationX = beside * WAY.toPx() }.told { on == w }) { Said(d, far) }
                    }
                }
            }
            // The one that is up says how high it is; the others are only there.
            val there = deeds.indices.filter { id(it) in made }
            val at = there.indexOf(of[0])
            // The room those that are not up are measured in: all there was, whatever the keyboard leaves of it now.
            val room = remember { arrayOfNulls<Constraints>(1) }
            Layout({ for (w in there) deeds[w]?.let { d -> key(w, d.key) {
                val shown = remember { mutableStateOf(false) }
                val pieces = remember { Pieces() }
                val now = shows && w == of[0]
                SideEffect { shown.value = now }
                LaunchedEffect(Unit) { pieces.come { shown.value } }
                Held(d, rising[w], shown, pieces)
            } } }, Modifier.there { opens || lifted }) { all, c ->
                val whole = room[0]?.takeIf { it.maxWidth == c.maxWidth && it.maxHeight >= c.maxHeight } ?: c.copy(minHeight = 0).also { room[0] = it }
                val each = all.mapIndexed { i, it -> it.measure(if (i == at) c.copy(minHeight = 0) else whole) }
                high = each.getOrNull(at)?.height ?: 0
                // As high as the highest, whichever is up: else the border would be drawn anew with every change of tab. The others lie under it and are not seen.
                layout(c.maxWidth, (each.maxOfOrNull { it.height } ?: 0).coerceAtMost(c.maxHeight)) { each.forEachIndexed { i, it -> it.placeWithLayer(0, 0, if (i == at) 1f else 0f) { alpha = if (i == at) 1f else 0f } } }
            }
        }
    }
}

/** What a deed's sheet holds; not made anew because another one is up. */
@Composable
private fun Held(d: Deed, r: Rising, shown: State<Boolean>, pieces: Pieces) =
    CompositionLocalProvider(LocalShown provides shown, LocalPieces provides pieces) { Column(Modifier.there { shown.value }) { d.body(this, r) } }

/** A deed's words: नव सत्र, *new session*, and at the right where, which steps aside as the sheet
 *  opens and says it in full. In a place that is deeper in a tab they pass as between tabs. */
@Composable
private fun Said(deed: Deed, far: () -> Float) = Passes(deed, { it.key }, { a, b -> b.deep >= a.deep }) { d ->
    val p = paint
    val ink = if (d.enabled) p.text else p.textDim
    Lines(hang = true) {
        Line(Modifier.step(47.dp), end = { Box(Modifier.told { far() < 1f }.graphicsLayer { alpha = 1 - far() }) { d.note() } }) {
            Row {
                if (LocalHindi.current) {
                    HindiInLine(d.words.hindi, ink, Modifier.padding(start = Guide.Bearing).alignByBaseline())
                    Spacer(Modifier.width(11.dp))
                }
                Words(d.words.english, Modifier.alignByBaseline(), color = ink, strong = true)
            }
        }
    }
}

/** Where a deed would be done: a machine, by its seal and, where there is room, its name. */
@Composable
fun On(machine: String) = Row {
    Seal(machine, 18.dp, Modifier.beside().alignByBaseline())
    if (!enlarged) Words(machine, Modifier.padding(start = 7.dp).widthIn(max = 110.dp).alignByBaseline(), color = paint.textDim)
}

/** How much of the sheet shows while it is closed. */
private val RISING = 64.dp
