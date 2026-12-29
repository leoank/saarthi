package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.material3.SnackbarHostState
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalContext
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.currentCompositionLocalContext
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.State
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.offset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import androidx.compose.ui.input.pointer.pointerInput
import kotlin.math.abs
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.runtime.currentCompositeKeyHash
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.util.addPointerInputChange

/** The sheets that are up, in the app's own window (ADR-0118), and those that are ready to be. */
class Sheets internal constructor() {
    internal val all = mutableStateListOf<Raised>()
    internal val anyUp = derivedStateOf { all.any { it.up.value } }
    /** The one that lies over the others, of those that are [what]. */
    internal fun top(what: (Raised) -> Boolean) = all.filter(what).maxByOrNull { it.nth }
}

private val LocalSheets = staticCompositionLocalOf<Sheets> { error("a sheet needs a SheetHost around it") }

/** One sheet, as whoever has it last said it. It outlives them for as long as it takes to go. [id] is the place in the app that has it. */
internal class Raised(val id: Int) {
    var locals by mutableStateOf<CompositionLocalContext?>(null)
    var dismiss by mutableStateOf({})
    var raise by mutableStateOf<(() -> Unit)?>(null)
    var content by mutableStateOf<@Composable ColumnScope.() -> Unit>({})
    /** It is up, or on its way there; else it is down, or on its way. */
    val up = mutableStateOf(false)
    /** The how manieth it was to be raised: it lies over those before it. */
    var nth by mutableIntStateOf(0)
    val pieces = Pieces()
    /** Whoever has it is still there: it is kept as it is while it is down. */
    var had = true
    /** Where its border is, in the window's pixels. */
    val line = Way(Float.NaN, Tokens.Motion.Sheet, name = "sheet")
    /** Where that stands when it is up, and where it comes from: the border of the pane under it. */
    var stands = Float.NaN
    var base = Float.NaN
    var sides = 0f..0f
    /** How much of it was there as it took another's place, and where. */
    private var since = Float.NaN
    private var was = 0f

    /** Seen, or about to be. */
    val seen get() = up.value || !line.at.isNaN() && line.at != line.goal || line.held

    /** How much of it is there, 0 to 1: by where its border is, and by nothing else. */
    fun there(): Float {
        val at = line.at
        if (at.isNaN() || stands.isNaN() || base == stands) return if (up.value) 1f else 0f
        val (x, k) = if (since.isNaN()) base to 0f else since to was
        return (if (at <= x) (if (x == stands) 1f else lerp(k, 1f, (x - at) / (x - stands))) else if (x == base) 0f else lerp(k, 0f, (at - x) / (base - x))).coerceIn(0f, 1f)
    }

    /** Goes on from where [other] is, in its place. */
    fun takes(other: Raised) {
        val k = other.there()
        line.put(other.line.at, other.line.speed)
        since = line.at
        was = k
        other.line.put(other.base)
    }

    /** Placed: it stands at [stands] when it is up and comes from [base]. */
    fun placed(stands: Float, base: Float, speed: Float) {
        val moved = stands != this.stands || base != this.base
        // It comes from where that border is now, which may be another than when it was made.
        if (line.at.isNaN()) line.put(base, speed) else if (!line.moves && line.at == this.base) line.put(base)
        this.stands = stands
        this.base = base
        val to = if (up.value) stands else base
        if (line.held || to == line.goal && line.at == to) return
        // Up already, it goes along with the keyboard and with its own height; down, with what it lies under.
        if (moved && !line.moves && (!up.value || settled)) line.put(to) else line.go(to)
    }

    /** It has stood where it is to stand. */
    var settled = false
    fun rests() { settled = up.value; if (up.value) since = Float.NaN }
}

/** What is over the app's pages: the sheets that anything in [content] raises. */
@Composable
fun SheetHost(notices: SnackbarHostState, content: @Composable () -> Unit) {
    val sheets = remember { Sheets() }
    CompositionLocalProvider(LocalSheets provides sheets, LocalBrim provides remember { Brim() }) {
        Box(Modifier.fillMaxSize().then(remember { Stir.watch() }).then(remember { sheets.caught() })) {
            // What lies under one is not there for a screen reader.
            Box(Modifier.fillMaxSize().told { !sheets.anyUp.value }) { content() }
            // By themselves, after the pages: as a phone is unfolded a page moves to another place on the screen, and what it had given a sheet to
            // hold was made anew in the middle of that, which ended the app.
            SubcomposeLayout(Modifier.fillMaxSize()) { c ->
                val all = subcompose(Unit) { for (r in sheets.all) key(r) { Standing(r, sheets) } }.map { it.measure(c) }
                layout(c.maxWidth, c.maxHeight) { for (one in all) one.place(0, 0) }
            }
            // What the page under them says at its foot or its head lies under them: that a fork was refused, for one.
            Said(sheets, notices, Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 8.dp))
        }
    }
}

@Composable
private fun Said(sheets: Sheets, notices: SnackbarHostState, modifier: Modifier) { if (sheets.anyUp.value) Notices(notices, modifier) }

/** A touch beside the sheet that is up lets it go, from the moment that it is asked for: it is taken here, before what is made of the sheet can
 *  take it. One that goes down lets every touch through to what comes; but a finger that draws on it takes hold of it, and may bring it back. */
private fun Sheets.caught(): Modifier = Modifier.pointerInput(this) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        val top = top { it.up.value }
        if (top != null && !top.stands.isNaN() && (down.position.y < top.stands || down.position.x !in top.sides)) {
            var still = true
            while (true) {
                val c = awaitPointerEvent(PointerEventPass.Initial).changes.first()
                if ((c.position - down.position).getDistance() > viewConfiguration.touchSlop) still = false
                c.consume()
                if (!c.pressed) break
            }
            if (still && top.up.value) top.dismiss()
            return@awaitEachGesture
        }
        val r = top { it.seen && !it.up.value && it.raise != null } ?: return@awaitEachGesture
        if (anyUp.value || down.position.y < r.line.at) return@awaitEachGesture
        val fingers = VelocityTracker()
        var drawn = 0f
        while (true) {
            val c = awaitPointerEvent(PointerEventPass.Initial).changes.first()
            fingers.addPointerInputChange(c)
            drawn += c.positionChange().y
            if (!r.line.held && r.seen && !r.up.value && abs(drawn) > viewConfiguration.touchSlop) r.line.hold()
            if (r.line.held) {
                r.line.hold((r.line.at + c.positionChange().y).coerceIn(r.stands, r.base))
                c.consume()
            }
            if (!c.pressed) break
        }
        if (!r.line.held) return@awaitEachGesture
        val speed = fingers.calculateVelocity().y
        val fast = 900 * density
        val back = speed < -fast || speed < fast && r.there() > 0.5f
        r.line.go(if (back) r.stands else r.base, speed)
        if (back) r.raise?.invoke()
    }
}

/** A sheet with the page's two borders and corners; the page behind it dims to 28%. Its border comes from where the one of
 *  the pane at the page's foot stands, or of the sheet whose place it takes, and goes back there; what it holds hangs on that border. There as
 *  long as whoever asks for it is, or with [up] while that says so: then it is made while nothing moves, stays as it is while it is down, and
 *  [raise] brings it back where a finger does. Only here [up] is asked: whoever has the sheet is not made anew as it comes and goes. */
@Composable
fun Sheet(dismiss: () -> Unit, up: () -> Boolean = { true }, raise: (() -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) {
    val shown = LocalShown.current
    val asked by rememberUpdatedState(up)
    val now = remember { derivedStateOf { asked() && shown.value } }
    val made = remember { mutableStateOf(Snapshot.withoutReadObservation { now.value }) }
    WithItsPage({ asked() && !shown.value }, dismiss)
    if (!made.value) return Readies(now, shown, made)
    val sheets = LocalSheets.current
    val locals = currentCompositionLocalContext
    val away = LocalFocusManager.current
    val id = currentCompositeKeyHash
    // One that is still on its way down, and was this one, turns round.
    val r = remember { sheets.all.firstOrNull { it.id == id && !it.had && !it.up.value } ?: Raised(id) }
    r.locals = locals
    r.dismiss = dismiss
    r.raise = raise
    r.content = content
    DisposableEffect(r) {
        r.had = true
        if (r !in sheets.all) sheets.all.add(r)
        onDispose {
            r.had = false
            if (r.up.value) { r.up.value = false; away.clearFocus() }
            if (!r.seen) sheets.all.remove(r)
        }
    }
    Raises(r, sheets, now)
}

/** It goes with the page that it is of. */
@Composable
private fun WithItsPage(left: () -> Boolean, dismiss: () -> Unit) { if (left()) LaunchedEffect(Unit) { dismiss() } }

/** A sheet that nobody asked for yet is made while nothing moves, once its page is there. */
@Composable
private fun Readies(now: State<Boolean>, shown: State<Boolean>, made: MutableState<Boolean>) {
    val wanted = now.value
    val seen = shown.value
    LaunchedEffect(wanted, seen) { if (wanted) made.value = true else if (seen) Stir.meanwhile { made.value = true } }
}

@Composable
private fun Raises(r: Raised, sheets: Sheets, now: State<Boolean>) {
    val away = LocalFocusManager.current
    val up = now.value
    DisposableEffect(r, up) {
        if (up) {
            away.clearFocus()
            // The place of one that goes is taken.
            if (!r.seen) sheets.top { it !== r && it.seen && !it.up.value }?.let { r.takes(it); if (!it.had) sheets.all.remove(it) }
            r.nth = sheets.all.maxOf { it.nth } + 1
            r.up.value = true
        } else if (r.up.value) {
            r.up.value = false
            away.clearFocus()
        }
        onDispose { }
    }
}

@Composable
private fun Standing(r: Raised, sheets: Sheets) {
    val p = paint
    val s = shapes()
    val brim = LocalBrim.current
    val scope = rememberCoroutineScope()
    fun under() = sheets.top { it.up.value && it.nth < r.nth }
    r.line.Runs { r.rests(); if (!r.up.value && !r.had) sheets.all.remove(r) }
    Leaves(r)
    LaunchedEffect(r) { r.pieces.come { r.up.value } }
    val foot = maxOf(36.dp, WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 8.dp)
    val clock = WindowInsets.statusBars.getTop(LocalDensity.current)
    val fast = 900 * LocalDensity.current.density
    var high by remember { mutableStateOf(0) }
    fun let(speed: Float) {
        val down = r.line.at - r.stands
        val go = down > 0 && (speed > fast || speed > -fast && down > high * 0.3f)
        // On from here as fast as the finger was.
        r.line.go(if (go) r.base else r.stands, speed)
        if (!go) return
        r.dismiss()
        // Whoever holds it may keep it.
        scope.launch { withFrameNanos { }; withFrameNanos { }; if (r.up.value) r.line.go(r.stands) }
    }
    fun pulled(by: Float): Float {
        val to = (r.line.at + by).coerceAtLeast(r.stands)
        val took = to - r.line.at
        r.line.hold(to)
        return took
    }
    val inner = remember {
        object : NestedScrollConnection {
            private val down get() = r.up.value && r.line.at > r.stands
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset =
                if (down && available.y < 0) Offset(0f, pulled(available.y)) else Offset.Zero
            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset =
                if (source == NestedScrollSource.UserInput && available.y > 0) Offset(0f, pulled(available.y)) else Offset.Zero
            override suspend fun onPreFling(available: Velocity): Velocity = if (r.line.held) { let(available.y); available } else Velocity.Zero
        }
    }
    val layer = rememberGraphicsLayer()
    // Where it stands, its left and its top.
    val at = remember { mutableStateOf(Offset.Zero) }
    val seen by remember(r) { derivedStateOf { r.seen } }
    Box(Modifier.fillMaxSize().layout { m, c -> val all = m.measure(c); layout(all.width, all.height) { all.place(0, if (r.seen) 0 else away(all.height), r.nth.toFloat()) } }.told { r.up.value }) {
        Box(
            Modifier.matchParentSize().drawBehind { drawRect(p.ground.copy(alpha = 0.72f * r.there())) }
                .semantics { onClick("Close it") { r.dismiss(); true } },
        )
        Box(Modifier.matchParentSize().overKeyboard { seen }.drawWithContent { drawContent(); if (!r.up.value) translate(at.value.x, at.value.y) { drawLayer(layer) } }) {
            Column(
                Modifier
                    .layout { m, c ->
                        val pane = traced("sheet") { m.measure(c.copy(minWidth = 0, maxWidth = minOf(c.maxWidth, 640.dp.roundToPx()), minHeight = 0, maxHeight = (c.maxHeight - clock).coerceAtLeast(0))) }
                        high = pane.height
                        layout(c.maxWidth, c.maxHeight) {
                            val x = (c.maxWidth - pane.width) / 2
                            val y = c.maxHeight - pane.height
                            at.value = Offset(x.toFloat(), y.toFloat())
                            r.sides = x.toFloat()..(x + pane.width).toFloat()
                            val bottom = c.maxHeight - foot.toPx()
                            val from = (under()?.line?.at ?: brim.seen).let { if (it.isNaN()) bottom else it }
                            r.placed(y + 20.dp.toPx(), from.coerceAtLeast(y + 20.dp.toPx()), if (under() == null) brim.speed else 0f)
                            // One that goes is only seen: it is drawn where it was, and is not there for a touch.
                            pane.place(x, if (r.up.value) y else away(c.maxHeight))
                        }
                    }
                    .semantics { paneTitle = "Sheet" }
                    .nestedScroll(inner)
                    .catches(r.line)
                    .draggable(rememberDraggableState { pulled(it) }, Orientation.Vertical, onDragStopped = { let(it) })
                    .drawWithContent { if (!r.up.value) layer.record { this@drawWithContent.drawContent() } else drawContent() }
                    .drawWithCache {
                        val n = leaves(size.width.toDp())
                        val head = 20.dp.toPx()
                        val bottom = size.height - foot.toPx()
                        val upper = strip(s, p, head, n, down = true)
                        val lower = strip(s, p, bottom, n, down = false)
                        onDrawWithContent {
                            // Over its own edge while it begins higher.
                            val top = (r.line.at - at.value.y).let { if (it.isNaN()) bottom else it }
                            drawRect(p.shade, Offset(0f, top - head), Size(size.width, head))
                            drawRect(p.shade, Offset(0f, bottom), Size(size.width, size.height - bottom))
                            // Over the pane it comes from, what that holds goes under the ground, and comes from under it.
                            val pane = (r.base - at.value.y).coerceIn(top.coerceAtMost(bottom), bottom)
                            drawRect(p.ground, Offset(0f, top), Size(size.width, pane - top))
                            drawRect(p.ground.copy(alpha = (r.there() / 0.35f).coerceAtMost(1f)), Offset(0f, pane), Size(size.width, bottom - pane))
                            if (top < bottom) clipRect(top = top, bottom = if (top > head) bottom else size.height) { this@onDrawWithContent.drawContent() }
                            with(upper) { draw(top) }
                            with(lower) { draw(bottom) }
                        }
                    }
                    .padding(top = 26.dp, bottom = foot + 6.dp)
                    // What it holds hangs on its border, and goes with it.
                    .layout { m, c -> val held = m.measure(c); layout(held.width, held.height) { held.place(0, (r.line.at - r.stands).let { if (it.isNaN()) 0 else it.roundToInt() }) } }
                    .graphicsLayer { alpha = Moves.veil(r.there()) }
                    .fillMaxWidth(),
            ) { r.locals?.let { CompositionLocalProvider(it) { CompositionLocalProvider(LocalShown provides r.up, LocalPieces provides r.pieces) { r.content(this) } } } }
        }
    }
}

/** In the room that the keyboard leaves, as long as it is [seen]: a sheet that is down keeps what it had, and is not measured in each frame in
 *  which the keyboard comes or goes under another's hand. */
@Composable
private fun Modifier.overKeyboard(seen: () -> Boolean): Modifier {
    val ime = WindowInsets.ime
    val had = remember { intArrayOf(0) }
    return consumeWindowInsets(ime).layout { m, c ->
        if (seen()) had[0] = ime.getBottom(this)
        val p = m.measure(c.offset(vertical = -had[0]))
        layout(p.width, p.height + had[0]) { p.place(0, 0) }
    }
}

/** *Back* lets it go while it is up. */
@Composable
private fun Leaves(r: Raised) = BackHandler(r.up.value) { r.dismiss() }
