package me.leoank.saarthi

import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.structuralEqualityPolicy
import kotlinx.coroutines.delay
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.util.lerp
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.ObserverModifierNode
import androidx.compose.ui.node.PointerInputModifierNode
import androidx.compose.ui.node.SemanticsModifierNode
import androidx.compose.ui.node.invalidateSemantics
import androidx.compose.ui.node.observeReads
import androidx.compose.ui.semantics.SemanticsPropertyReceiver
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.unit.IntSize
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlin.math.abs
import androidx.compose.animation.core.Spring
import androidx.activity.compose.BackHandler
import kotlinx.coroutines.CoroutineScope
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.ui.layout.Layout
import androidx.compose.animation.core.spring
import androidx.compose.runtime.key

/** What moves in the app (ADR-0118): what one touches becomes what comes. Three things travel, a session's title, the border of
 *  the pane at a page's foot and a row to its new section. Each is a [Way], or where Compose keeps the place itself, goes by the same
 *  springs: none swings past its end, and none has a clock. */
object Moves {
    fun <T> of(stiff: Float) = spring<T>(Spring.DampingRatioNoBouncy, stiff)

    /** What fades hangs on what moves, from 0 to 1: it is there a little before that has arrived, and gone as the other comes. */
    fun veil(there: Float) = ((there - 0.45f) / 0.5f).coerceIn(0f, 1f)
}

/** Whether what this is in is seen. The pages of the tabs, and the sheets that one goes to and fro between, stay as they are while something
 *  else is shown, so that a change is a change of what is placed. */
val LocalShown = staticCompositionLocalOf<State<Boolean>> { mutableStateOf(true) }

/** Does [what] each time this comes to be seen, or one of [keys] is another while it is, and stops it as it goes. Where it was there before and is
 *  only shown again, what brought it comes to rest first. Nothing is made anew for it. */
@Composable
fun WhileShown(vararg keys: Any?, what: suspend CoroutineScope.() -> Unit) {
    val shown = LocalShown.current
    val again = remember { booleanArrayOf(false) }
    LaunchedEffect(*keys) {
        snapshotFlow { shown.value }.collectLatest { now ->
            if (!now) again[0] = true
            else {
                if (again[0]) Stir.still()
                again[0] = false
                coroutineScope(what)
            }
        }
    }
}

/** What [of] says, as it was last seen: news that comes meanwhile waits until this is seen again and what brought it has come to rest. */
@Composable
fun <T> asSeen(of: () -> T): State<T> {
    val shown = LocalShown.current
    val live = remember { mutableStateOf(Snapshot.withoutReadObservation { shown.value }) }
    WhileShown { try { live.value = true; awaitCancellation() } finally { live.value = false } }
    val latest by rememberUpdatedState(of)
    return remember {
        var last: Pair<T, Unit>? = null
        derivedStateOf(structuralEqualityPolicy()) { if (live.value || last == null) latest().also { last = it to Unit } else last!!.first }
    }
}

/** The time, again every second while this is seen and [any] goes on. It is read as late as can be: what says another word by it is made anew, and
 *  nothing around that. */
@Composable
fun clock(any: Boolean = true): State<Long> {
    val now = remember { mutableLongStateOf(System.currentTimeMillis()) }
    WhileShown(any) { while (any) { Stir.still(); now.longValue = System.currentTimeMillis(); delay(1000) } }
    return now
}

/** What is there only while it is asked for. That is asked here alone, so that whoever has it is not made anew by it. */
@Composable
fun When(asked: () -> Boolean, content: @Composable () -> Unit) { if (asked()) content() }

/** *Back*, while this is seen. */
@Composable
fun OnBack(enabled: Boolean = true, back: () -> Unit) = BackHandler(enabled && LocalShown.current.value, back)

/** Where the titles stand on the pages that are there, and the one that is on its way from one page to another. */
class Titles internal constructor() {
    internal val at = HashMap<Pair<Any, String>, LayoutCoordinates>()
    internal var host: LayoutCoordinates? = null
    internal var flight by mutableStateOf<Flight?>(null)

    internal fun where(page: Any, title: String): Offset? {
        val h = host?.takeIf { it.isAttached } ?: return null
        return at[page to title]?.takeIf { it.isAttached }?.let { h.localPositionOf(it) }
    }
}

/** [title] with its [words], on its way to where it stands on the page [to]. */
internal class Flight(val title: String, val words: String, from: Offset, var to: Any) {
    val x = Way(from.x, Tokens.Motion.Page)
    val y = Way(from.y, Tokens.Motion.Page, name = "title")
}

/** The titles of the page one is on. */
internal class OnPage(val titles: Titles, val page: Any, val leaving: () -> Boolean, val comes: Modifier)
internal val LocalOnPage = compositionLocalOf<OnPage?> { null }

/** The key of a session's page. */
fun pageOf(node: String, session: String) = "s/$node/$session"

/** The title of what a page can be opened of, by the key of that page: it goes to that page's head, and back. */
fun Modifier.titleOf(key: String?): Modifier = if (key == null) this else composed {
    val on = LocalOnPage.current ?: return@composed this
    DisposableEffect(on, key) { onDispose { on.titles.at.remove(on.page to key) } }
    onPlaced { on.titles.at[on.page to key] = it }.graphicsLayer { alpha = if (on.titles.flight?.title == key) 0f else 1f }
}

/** What stands over the pane of a page that has one, as that page comes. */
@Composable
fun Modifier.comesOver(): Modifier = LocalOnPage.current?.let { then(it.comes) } ?: this

/** Not there for a finger or a screen reader while it is not [shown]. That is asked where it is needed, so that what is in it need not be made
 *  anew as it goes or comes. */
fun Modifier.there(shown: () -> Boolean): Modifier = told(shown).then(Kept(shown))

/** The same for a screen reader alone: what a finger does there goes on to what lies under it. */
fun Modifier.told(shown: () -> Boolean): Modifier = then(Told(shown))

private data class Told(val shown: () -> Boolean) : ModifierNodeElement<ToldNode>() {
    override fun create() = ToldNode(shown)
    override fun update(node: ToldNode) { node.shown = shown; node.look() }
}

private class ToldNode(var shown: () -> Boolean) : Modifier.Node(), SemanticsModifierNode, ObserverModifierNode {
    private var now = true
    override val shouldClearDescendantSemantics get() = !now
    override fun SemanticsPropertyReceiver.applySemantics() {}
    override fun onAttach() = look()
    override fun onObservedReadsChanged() = look()

    fun look() {
        val was = now
        observeReads { now = shown() }
        if (was != now) invalidateSemantics()
    }
}

private data class Kept(val shown: () -> Boolean) : ModifierNodeElement<KeptNode>() {
    override fun create() = KeptNode(shown)
    override fun update(node: KeptNode) { node.shown = shown }
}

private class KeptNode(var shown: () -> Boolean) : Modifier.Node(), PointerInputModifierNode {
    override fun onCancelPointerInput() {}
    override fun onPointerEvent(pointerEvent: PointerEvent, pass: PointerEventPass, bounds: IntSize) {
        if (pass == PointerEventPass.Initial && !shown()) pointerEvent.changes.forEach { it.consume() }
    }
}

/** Takes every touch before what is in it does. */
fun Modifier.deaf(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
}

/** One of the pages that are there: how much of it is, 0 to 1, and how far its content has been made. */
private class Leaf<S>(val key: String, page: S, val waits: Boolean, whole: Boolean) {
    var page by mutableStateOf(page)
    val there = Way(0f, Tokens.Motion.Page, 0.004f)
    val shown = mutableStateOf(false)
    /** As high as it may be so far. */
    var made by mutableIntStateOf(if (whole) Int.MAX_VALUE else 0)
    /** It goes as large as it was, though the tabs have come or gone under it. */
    var room: Constraints? = null
    /** What there was the last time it was asked, and one more each time that it is shown where that is another room than its own. */
    var given: Constraints? = null
    var again by mutableIntStateOf(0)
}

/** One page after another: the one that goes fades as the next comes, and the title of what was opened, or is left, goes from where
 *  it stood to where it stands. How [deep] a page is says whether it is gone into. Between two that lie at the top, the tabs' own, nothing
 *  moves but what the tabs move. The page that goes takes no touch, the one that comes takes them at once. One with a pane at its foot fades
 *  in what is over that by itself ([comesOver]): the pane is there at once.
 *
 *  A page that [stays] is not made again when one comes back to it: while it is [near] it is there, drawn and out of sight. Those
 *  at the top are made [ahead], while nothing moves, a few rows in a frame. [content] gives what a page shows once, and again only where
 *  [anew] is another: that something around the pages is another makes none of them anew. */
@Composable
fun <S : Any> Pages(
    of: S, named: (S) -> String, deep: (S) -> Int, stays: (S) -> Boolean, pane: (S) -> Boolean, title: (S) -> Pair<String, String>?,
    near: List<S>, ahead: Boolean, anew: Any?, content: (page: S, leaving: () -> Boolean) -> @Composable () -> Unit,
) {
    val titles = remember { Titles() }
    val kept = rememberSaveableStateHolder()
    val latest by rememberUpdatedState(of)
    val leaves = remember { ArrayList<Leaf<S>>() }
    var changed by remember { mutableIntStateOf(0) }
    val here = named(of)
    // Read so that this is done again when one was added, or taken away.
    changed.let { if (leaves.none { it.key == here }) leaves += Leaf(here, of, waits = true, whole = deep(of) > 0).also { it.shown.value = true } }
    // The page before this one, until this one was seen.
    val was = remember { arrayOfNulls<Any>(1) }
    val rise = with(LocalDensity.current) { 10.dp.toPx() }
    SideEffect {
        @Suppress("UNCHECKED_CAST")
        val before = was[0] as S?
        was[0] = of
        val now = leaves.first { it.key == here }
        now.page = of
        if (before != null && named(before) == here) return@SideEffect
        // Between the tabs, and at the very first, it is there at once.
        val cut = before == null || deep(before) == 0 && deep(of) == 0
        for (l in leaves) {
            l.shown.value = l === now
            if (l === now && l.given != l.room) l.again++
            val goal = if (l === now) 1f else 0f
            if (cut) l.there.put(goal) else l.there.go(goal)
        }
        val id = before?.let { listOf(of, it).firstNotNullOfOrNull { a -> title(a)?.first?.takeIf { t -> titles.at.containsKey(named(it) to t) } } }
        // One that is on its way already goes on from where it is, as fast as it is.
        val flies = titles.flight?.takeIf { it.title == id }
        if (flies != null) flies.to = here
        else titles.flight = id?.let { titles.where(named(before), it)?.let { from -> Flight(it, (title(of) ?: title(before))?.second.orEmpty(), from, here) } }
    }
    val by = near.map(named)
    /** Those that were left and are not to stay go once they are not seen any more. */
    fun tidy() { if (leaves.removeAll { it.key != named(latest) && !it.there.moves && !(stays(it.page) && it.key in by) }) changed++ }
    val missing = if (ahead) near.firstOrNull { deep(it) == 0 && leaves.none { l -> l.key == named(it) } } else null
    LaunchedEffect(missing?.let(named), changed) { if (missing != null) Stir.meanwhile { if (leaves.none { it.key == named(missing) }) { leaves += Leaf(named(missing), missing, waits = false, whole = false); changed++ } } }
    LaunchedEffect(by) { Stir.still(); tidy() }
    val go = remember { { tidy() } }
    val away = remember { { key: String -> key != named(latest) } }
    Box(Modifier.fillMaxSize().clipToBounds().onPlaced { titles.host = it }) {
        for (l in leaves) key(l.key) { One(l, deep(l.page) > 0, pane(l.page), if (stays(l.page)) kept else null, titles, rise, anew, away, go, content) }
        titles.flight?.let { Flying(titles, it) }
    }
}

/** One of the pages that are there. Which one is shown is asked where it is laid and where it is drawn: a change of page makes none of those
 *  anew that were there, and measures none. What is not shown lies where it will be seen, drawn, under the one that is, and lets nothing through. */
@Composable
private fun <S : Any> One(
    l: Leaf<S>, deeper: Boolean, pane: Boolean, kept: SaveableStateHolder?, titles: Titles, rise: Float, anew: Any?, away: (String) -> Boolean, go: () -> Unit,
    content: (page: S, leaving: () -> Boolean) -> @Composable () -> Unit,
) {
    l.there.Runs(go)
    val leaving = remember { { away(l.key) } }
    val comes = remember { Modifier.graphicsLayer { alpha = Moves.veil(l.there.at); translationY = if (deeper) rise * (1 - l.there.at) else 0f } }
    Grows(l)
    val size = Modifier.fillMaxSize().layout { m, c ->
        // Not measured because it is shown, or is not any more.
        l.again
        l.given = c
        if (Snapshot.withoutReadObservation { l.shown.value }) l.room = c
        val room = l.room ?: c.also { l.room = it }
        val p = traced("page of ${l.key.substringBefore('/')}") { m.measure(if (room.maxHeight > l.made) room.copy(minHeight = 0, maxHeight = l.made) else room) }
        layout(c.maxWidth, c.maxHeight) { p.place(0, 0, if (l.shown.value) 1f else 0f) }
    }
    val on = remember { OnPage(titles, l.key, leaving, comes) }
    Box((if (pane) size else size.then(comes)).there { l.shown.value }) {
        // One that comes for the first time is made in the frame after the touch, in which the page before it goes.
        if (l.waits) Later { Body(l.page, anew, leaving, on, l.shown, kept, l.key, content) }
        else Body(l.page, anew, leaving, on, l.shown, kept, l.key, content)
    }
}

/** Where what is not shown lies: out of sight and of every finger's reach, but drawn, so that it has only to be laid in its place. */
internal fun away(height: Int) = 4 * height

/** What a page shows. It is not made anew because another page is shown: what it was given to do asks for itself where it is. */
@Composable
private fun <S : Any> Body(page: S, anew: Any?, leaving: () -> Boolean, on: OnPage, shown: State<Boolean>, kept: SaveableStateHolder?, key: String, content: (S, () -> Boolean) -> @Composable () -> Unit) {
    val once = remember(page, anew) { content(page, leaving) }
    CompositionLocalProvider(LocalOnPage provides on, LocalShown provides shown) {
        if (kept != null) kept.SaveableStateProvider(key, once) else once()
    }
}

/** A tab's page grows from its head by a row or two in a frame: one that is made before it is asked for only while nothing moves, one that is
 *  shown in every frame. */
@Composable
private fun <S> Grows(l: Leaf<S>) {
    val row = with(LocalDensity.current) { 90.dp.roundToPx() }
    val most = LocalWindowInfo.current.containerSize.height
    LaunchedEffect(l) {
        while (l.made < most) if (l.shown.value) { withFrameNanos { }; l.made += 2 * row } else Stir.meanwhile({ l.shown.value }) { l.made += row }
        l.made = Int.MAX_VALUE
    }
}

@Composable
private fun Flying(titles: Titles, f: Flight) {
    LaunchedEffect(f) {
        // The page that comes has been laid out by then; if the title is not on it, there is nowhere to go.
        for (i in 1..6) { withFrameNanos { }; if (titles.where(f.to, f.title) != null) break }
        frames { s ->
            // Where it stands is asked again each time: the page may be scrolled meanwhile, or be another by now.
            val to = titles.where(f.to, f.title)
            if (to == null || s == null) return@frames false
            for ((w, at) in listOf(f.x to to.x, f.y to to.y)) { w.go(at); w.step(s) }
            f.x.moves || f.y.moves
        }
        if (titles.flight === f) titles.flight = null
    }
    Words(
        f.words,
        Modifier.widthIn(max = LocalPage.current - Guide.Text - 64.dp).graphicsLayer { translationX = f.x.at; translationY = f.y.at }.clearAndSetSemantics {},
        strong = true, lines = if (enlarged || LocalNarrow.current) 2 else 1,
    )
}

/** Where the pane's border at a page's foot stands, in the window's pixels from its top, or the area's over the tabs; and where that is
 *  seen, and how fast it goes. From there the next one goes on, a session's pane or a sheet. */
class Brim {
    var top = Float.NaN; var at = Float.NaN; var speed = 0f
    /** How far over its place a menu has raised it ([Raises]). */
    var raised = 0f
    /** Where a sheet comes from. */
    val seen get() = top - raised
}

val LocalBrim = staticCompositionLocalOf { Brim() }

/** How a pane at a page's foot comes: its border goes from where the last one stood to its own place, and what it holds, which
 *  is [held], fades in by how far that has come. */
class Rise internal constructor(name: String) {
    internal val line = Way(0f, Tokens.Motion.Page, name = name)
    /** Where the border was as what it holds now came, or would have been by how much of that is there. */
    private var from by mutableFloatStateOf(Float.NaN)
    private var top by mutableFloatStateOf(Float.NaN)
    private var of: Any? = null
    private var with: Any? = null
    /** How far beside its place it is drawn. */
    internal val off get() = if (top.isNaN()) 0f else line.at - top
    internal val holds get() = Moves.veil(come)
    private val come get() = if (from.isNaN() || from == top) 1f else (1 - abs(off) / abs(from - top)).coerceIn(0f, 1f)

    /** Placed with its border at [top]: how far from there it is drawn. */
    internal fun placed(top: Float, brim: Brim, of: Any?, with: Any?): Float {
        val first = this.top.isNaN()
        if (first && !brim.at.isNaN()) line.put(brim.at, brim.speed)
        if (first && brim.at.isNaN()) line.put(top)
        else if (first || of != this.of) { from = line.at; this.top = top; line.go(top) }
        else if (top != this.top) {
            // By itself its place goes with the keyboard, and with what is written.
            if (line.moves || with != this.with) {
                val has = come
                from = if (has < 1f) top + (line.at - top) / (1 - has) else Float.NaN
                line.go(top)
            } else line.put(top)
        }
        this.top = top
        this.of = of
        this.with = with
        brim.top = top
        brim.at = line.at
        brim.speed = line.speed
        return off
    }

    /** It is not placed any more: the next time it comes anew. */
    internal fun leave() { top = Float.NaN }
}

@Composable
fun rememberRise(name: String = "pane"): Rise = remember { Rise(name) }

/** What a pane holds, under its border. */
fun Modifier.held(rise: Rise): Modifier = graphicsLayer { alpha = rise.holds }

/** A pane at a page's foot that comes, and that moves on as what it is there for changes: [of], with which it holds something else, or
 *  [with], at which only its height does; or raised [by] a list in it. */
@Composable
fun Modifier.rises(rise: Rise, of: Any?, with: Any?, by: Raises? = null): Modifier {
    val brim = LocalBrim.current
    val on = LocalOnPage.current
    val ground = paint.ground
    rise.line.Runs()
    // Behind the page's foot while it comes from below, and on its own ground while it comes from above.
    return (if (by == null) this else raised(by)).graphicsLayer { clip = true; shape = if (by == null) OverFoot else Over(by.under()) }.layout { m, c ->
        val p = m.measure(c)
        layout(p.width, p.height) {
            // A page that goes has said where it stood.
            val y = coordinates?.takeIf { on?.leaving?.invoke() != true }?.positionInRoot()?.y?.let { rise.placed(it + RIM.toPx() + (by?.up() ?: 0), brim, of, with) } ?: 0f
            brim.raised = by?.up()?.toFloat() ?: 0f
            p.place(0, y.roundToInt())
        }
    }.drawBehind { if (rise.off < 0) drawRect(ground, Offset(0f, size.height - 1), Size(size.width, 1 - rise.off)) }
}

/** A pane that rises for a list in its middle and comes down again, while what is under the list stays where it is and what is over the pane is
 *  not laid anew: the list has its room at all times, behind the pane's foot, and only what is drawn goes. [rows] is how many there are. */
class Raises(private val rows: () -> Int) {
    private val way = Way(0f, Tokens.Motion.Page, name = "menu")
    private var most by mutableIntStateOf(0)
    private var row by mutableIntStateOf(0)

    /** How far it is up, in whole pixels; read where something is placed or drawn. */
    fun up(): Int = way.at.roundToInt()

    /** The list may be so high, and has rows of so much. */
    fun fits(most: Int, row: Int) { this.most = most; this.row = row }

    internal val room get() = most
    /** So much of the pane is behind its foot. */
    internal fun under() = most - up()
    internal fun goes() { val to = (rows() * row).coerceAtMost(most).toFloat(); if (way.goal != to) way.go(to) }

    suspend fun run(there: () -> Unit) = way.run { if (way.at == 0f) there() }
}

/** The pane that [by] raises. It says that it is as high as without the list. What clips it is to be in here: a screen reader takes that for as
 *  large as it is laid. */
private fun Modifier.raised(by: Raises): Modifier = layout { m, c ->
    val p = m.measure(c)
    layout(p.width, p.height - by.room) { by.goes(); p.placeWithLayer(0, -by.up()) }
}

/** Nothing is seen under its own foot, and everything over it. */
private data class Over(val foot: Int) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density) = Outline.Rectangle(Rect(0f, -100_000f, size.width, size.height - foot))
}

private val OverFoot = Over(0)

/** What is long comes a piece in a frame into the room that it will have, so that a page is there with its first frame and none takes long:
 *  from its head down, or from its [foot] up while there is more of it than there is room ([more]). */
@Composable
fun Modifier.grows(foot: Boolean = false, more: () -> Boolean = { true }): Modifier {
    val piece = with(LocalDensity.current) { 130.dp.roundToPx() }
    val most = LocalWindowInfo.current.containerSize.height
    var made by remember { mutableIntStateOf(0) }
    val shown = LocalShown.current
    LaunchedEffect(Unit) {
        while (made < most) if (shown.value) { withFrameNanos { }; made += piece } else Stir.meanwhile({ shown.value }) { made += piece }
        made = Int.MAX_VALUE
    }
    return layout { m, c ->
        val now = minOf(made, c.maxHeight)
        val p = m.measure(c.copy(minHeight = minOf(now, c.minHeight), maxHeight = now))
        layout(p.width, maxOf(p.height, c.minHeight)) { p.place(0, if (foot && more()) maxOf(p.height, c.minHeight) - p.height else 0) }
    }
}

/** How much of what comes in [Piece]s may be made, and how many have asked. */
class Pieces internal constructor() {
    internal var may by mutableIntStateOf(0)
    internal var asked by mutableIntStateOf(0)

    /** One more while nothing moves; or three in every frame, once it is [shown]. What is asked for while nobody sees it, as when the machine has
     *  answered, comes so as well. */
    internal suspend fun come(shown: () -> Boolean) {
        while (true) {
            snapshotFlow { asked > may || asked > 0 && shown() }.first { it }
            while (asked > may) if (shown()) { withFrameNanos { }; may += 3 } else Stir.meanwhile(shown) { may++ }
            if (shown()) break
        }
        // What comes into it once it is seen is no part of its coming.
        may = Int.MAX_VALUE
    }
}

internal val LocalPieces = staticCompositionLocalOf<Pieces?> { null }

/** A part of a sheet, which comes in a frame of its own: a sheet is made before one asks for it, and the whole of one takes several frames. What
 *  a list has needs none, as that [grows]. */
@Composable
fun Piece(content: @Composable () -> Unit) {
    val all = LocalPieces.current ?: return content()
    val nth = remember { Snapshot.withoutReadObservation { all.asked++ } }
    val now by remember { derivedStateOf { nth < all.may } }
    if (now) content()
}

/** What is not the first of a page waits for the frame after that, or for one of the [next]. */
@Composable
fun Later(next: Int = 1, content: @Composable () -> Unit) {
    var now by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { repeat(next) { withFrameNanos { } }; now = true }
    if (now) content()
}

/** How much of what stands at the place [of] is seen from [at], 0 to 1. What stands beside it is gone before it comes, so that no two are ever
 *  read over each other, and what is only passed by is not seen: that goes by too fast. */
internal fun seen(of: Int, at: Float, speed: Float) = (1 - 2.2f * abs(at - of)).coerceAtLeast(0f) * (1 - (abs(speed) - 11) / 7).coerceIn(0f, 1f)

/** One thing in the place of another, which goes to the side as this comes from the other: from the right where it is [on] from the one
 *  before. Turned on the way, both go back from where they are. */
@Composable
fun <T> Passes(of: T, named: (T) -> Any, on: (from: T, to: T) -> Boolean, modifier: Modifier = Modifier, content: @Composable (T) -> Unit) {
    val way = remember { Way(0f, Tokens.Motion.Page, 0.002f) }
    // Each has its place in a row.
    val row = remember { ArrayList<Pair<Int, T>>() }
    var changed by remember { mutableIntStateOf(0) }
    changed.let {
        val had = row.indexOfFirst { named(it.second) == named(of) }
        if (had >= 0) row[had] = row[had].first to of
        else row += (if (row.isEmpty()) 0 else if (on(row.last().second, of)) row.maxOf { it.first } + 1 else row.minOf { it.first } - 1) to of
    }
    val now = row.first { named(it.second) == named(of) }
    SideEffect { way.go(now.first.toFloat()) }
    way.Runs { if (row.removeAll { it.first.toFloat() != way.goal }) changed++ }
    val all = row.sortedBy { it.first }
    Layout(
        modifier = modifier,
        content = {
            for ((place, each) in all) key(named(each)) {
                val look = Modifier.graphicsLayer { alpha = seen(place, way.at, way.speed); translationX = (place - way.at) * size.width / 7 }
                Box(if (place == now.first) look else look.deaf().clearAndSetSemantics {}, propagateMinConstraints = true) { content(each) }
            }
        },
    ) { boxes, c ->
        val each = boxes.map { it.measure(c.copy(minHeight = 0)) }
        // As high as what is there, and in between two in between.
        val next = all.indexOfFirst { it.first >= way.at }.let { if (it < 0) all.lastIndex else it }
        val last = (next - 1).coerceAtLeast(0)
        val part = if (next == last) 1f else ((way.at - all[last].first) / (all[next].first - all[last].first)).coerceIn(0f, 1f)
        layout(each.maxOf { it.width }, lerp(each[last].height.toFloat(), each[next].height.toFloat(), part).roundToInt().coerceIn(c.minHeight, c.maxHeight)) { each.forEach { it.place(0, 0) } }
    }
}

/** What is there with a cut, and comes as a page does. */
@Composable
fun Modifier.comes(): Modifier {
    val there = remember { Way(0f, Tokens.Motion.Page, 0.004f).also { it.go(1f) } }
    there.Runs()
    return graphicsLayer { alpha = Moves.veil(there.at) }
}

/** What was in the pane at the foot and comes into the talk goes up from there. */
@Composable
fun Modifier.lifted(yes: Boolean): Modifier {
    val lifts = remember { yes }
    if (!lifts) return this
    val brim = LocalBrim.current
    val way = remember { Way(0f, Tokens.Motion.Page) }
    val far = remember { floatArrayOf(Float.NaN) }
    val most = with(LocalDensity.current) { 400.dp.toPx() }
    way.Runs()
    return onPlaced {
        // Once, by where it stands: what comes after it may push it on, and that is not its own way.
        if (far[0].isNaN()) { far[0] = (brim.top - it.positionInRoot().y).takeIf { f -> !f.isNaN() }?.coerceIn(0f, most) ?: 0f; way.put(far[0]); way.go(0f) }
    }.graphicsLayer {
        translationY = way.at
        alpha = if (far[0] > 0f) ((1 - way.at / far[0]) / 0.3f).coerceIn(0f, 1f) else 1f
    }
}

/** How far what is asked is answered, 0 to 1: its leaf shuts by it. */
val LocalShut = compositionLocalOf<() -> Float> { { 0f } }

/** A touch that sends something: a light tick. Android's own setting for the feel of a touch holds. */
fun View.tick() { performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK) }

/** *Deny*: two knocks. */
fun View.refuse() {
    performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
    postDelayed({ performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY) }, Tokens.Motion.Knock.toLong())
}
