package me.leoank.saarthi

import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.snap
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import androidx.compose.ui.geometry.lerp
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
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

/** What moves in the app (ADR-0118): what one touches becomes what comes. Three things travel, a session's title, the border of
 *  the pane at a page's foot and a row to its new section, by one curve and the times of design/tokens.json. */
object Moves {
    val Curve = Tokens.Motion.Ease.let { (a, b, c, d) -> CubicBezierEasing(a, b, c, d) }
    fun <T> of(ms: Int, after: Int = 0) = tween<T>(ms, after, Curve)
}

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

/** [title] with its [words], on its way to where it stands on the page [to]; [now] is where it was drawn last. */
internal class Flight(val title: String, val words: String, val from: Offset, val to: Any) { var now = from }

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

/** Takes every touch before what is in it does. */
fun Modifier.deaf(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
}

/** One page after another: the one that goes fades as the next comes, and the title of what was opened, or is left, goes from where
 *  it stood to where it stands. How [deep] a page is says whether it is gone into. Between two that lie at the top, the tabs' own, nothing
 *  moves but what the tabs move. The page that goes takes no touch, the one that comes takes them at once, and a page to which one
 *  goes back is as it was left, if it [stays]. One with a pane at its foot fades in what is over that by itself ([comesOver]): the pane is
 *  there at once. */
@Composable
fun <S : Any> Pages(of: S, key: (S) -> String, deep: (S) -> Int, stays: (S) -> Boolean, pane: (S) -> Boolean, title: (S) -> String?, content: @Composable (page: S, leaving: () -> Boolean) -> Unit) {
    val titles = remember { Titles() }
    val kept = rememberSaveableStateHolder()
    val latest by rememberUpdatedState(of)
    // The page before this one, until this one was seen.
    val was = remember { arrayOf<Any>(of) }
    val rise = with(LocalDensity.current) { 10.dp.toPx() }
    @Suppress("UNCHECKED_CAST")
    val before = was[0] as S
    SideEffect {
        if (key(before) != key(of)) {
            val id = listOf(of, before).firstNotNullOfOrNull { a -> key(a).takeIf { title(a) != null && titles.at.containsKey(key(before) to it) } }
            // One that is on its way already goes on from where it is.
            val from = id?.let { titles.flight?.takeIf { f -> f.title == id }?.now ?: titles.where(key(before), id) }
            titles.flight = if (id != null && from != null) Flight(id, (title(of) ?: title(before)).orEmpty(), from, key(of)) else null
        }
        was[0] = of
    }
    Box(Modifier.fillMaxSize().clipToBounds().onPlaced { titles.host = it }) {
        var n by remember { mutableIntStateOf(0) }
        AnimatedContent(
            of, contentKey = key,
            transitionSpec = {
                val (a, b) = deep(initialState) to deep(targetState)
                // As large at once as it is to be: a size on its way would stand beside its place.
                ContentTransform(EnterTransition.None, if (a == 0 && b == 0) ExitTransition.None else fadeOut(Moves.of(Tokens.Motion.Go)), (++n).toFloat(), null)
            },
            label = "page",
        ) { page ->
            val here = key(page)
            val roots = remember { deep(before) == 0 && deep(page) == 0 }
            val further = remember { deep(page) > deep(before) }
            val there = transition.animateFloat({ if (roots) snap() else Moves.of(Tokens.Motion.Come, 50) }, label = "comes") { if (it == EnterExitState.PreEnter) 0f else 1f }
            val up = transition.animateFloat({ if (roots) snap() else Moves.of(Tokens.Motion.Page) }, label = "up") { if (it == EnterExitState.PreEnter && further) 1f else 0f }
            val comes = remember { Modifier.graphicsLayer { alpha = there.value; translationY = rise * up.value } }
            val leaving = { here != key(latest) }
            val body = @Composable { CompositionLocalProvider(LocalOnPage provides remember(here) { OnPage(titles, here, leaving, comes) }) { content(page, leaving) } }
            // It goes as large as it was, though the tabs have come or gone under it.
            val room = remember { arrayOf(Constraints()) }
            val size = Modifier.fillMaxSize().layout { m, c ->
                if (!leaving()) room[0] = c
                val p = m.measure(room[0])
                layout(c.maxWidth, c.maxHeight) { p.place(0, 0) }
            }
            val whole = if (pane(page)) size else size.then(comes)
            Box(if (leaving()) whole.deaf().clearAndSetSemantics {} else whole) {
                if (stays(page)) kept.SaveableStateProvider(here) { body() } else body()
            }
        }
        titles.flight?.let { Flying(titles, it) }
    }
}

@Composable
private fun Flying(titles: Titles, f: Flight) {
    val t = remember(f) { Animatable(0f) }
    LaunchedEffect(f) {
        // The page that comes has been laid out by then; if the title is not on it, there is nowhere to go.
        withFrameNanos { }
        withFrameNanos { }
        if (titles.where(f.to, f.title) != null) t.animateTo(1f, Moves.of(Tokens.Motion.Page))
        if (titles.flight === f) titles.flight = null
    }
    Words(
        f.words,
        Modifier.widthIn(max = LocalPage.current - Guide.Text - 64.dp).graphicsLayer {
            // Where it stands on the new page is asked again each time: that may be scrolled meanwhile.
            titles.where(f.to, f.title)?.let { f.now = lerp(f.from, it, t.value) }
            translationX = f.now.x
            translationY = f.now.y
        }.clearAndSetSemantics {},
        strong = true, lines = if (enlarged || LocalNarrow.current) 2 else 1,
    )
}

/** Where the pane's border at a page's foot stands, in the window's pixels from its top, or the area's over the tabs: from there the
 *  next one goes on, a session's pane or a sheet. */
class Brim { var top = Float.NaN }

val LocalBrim = staticCompositionLocalOf { Brim() }

/** How a pane at a page's foot comes: its border goes from where the last one stood to its own place, and what it holds, which
 *  is [held], fades in. */
class Rise internal constructor() {
    internal val t = Animatable(1f)
    /** Where it was drawn as it began to move. */
    internal var from by mutableFloatStateOf(0f)
    internal var moves by mutableIntStateOf(0)
    /** Set as it is placed, before its clock has been turned back. */
    internal var fresh by mutableStateOf(false)
    /** How far beside its place it is drawn. */
    internal var off by mutableFloatStateOf(0f)
    internal var fades by mutableStateOf(false)
    internal var began = false
    internal var of: Any? = null
    internal var with: Any? = null
    internal var last = Float.NaN
    internal val far get() = if (fresh) 1f else 1 - t.value
    internal val holds get() = if (!fades) 1f else if (fresh) 0f else ((t.value - 0.35f) / 0.6f).coerceIn(0f, 1f)

    /** Placed with its border at [top]: how far from there it is drawn. */
    internal fun placed(top: Float, brim: Brim, of: Any?, with: Any?): Float {
        if (!began || of != this.of || with != this.with) {
            val at = if (began) last + off else brim.top
            // Also where it has not moved yet: it may be placed once more in this frame, as high as it is now.
            if (!at.isNaN()) { from = at; fades = !began || of != this.of; fresh = true; moves++ }
            began = true
            this.of = of
            this.with = with
        }
        last = top
        brim.top = top
        // To where it stands now: what is over it may still have come to its size.
        off = (from - top) * far
        return off
    }

    @Composable
    internal fun Clock() = LaunchedEffect(moves) {
        if (moves == 0) return@LaunchedEffect
        t.snapTo(0f)
        fresh = false
        t.animateTo(1f, Moves.of(Tokens.Motion.Page))
    }
}

@Composable
fun rememberRise(): Rise = remember { Rise() }

/** What a pane holds, under its border. */
fun Modifier.held(rise: Rise): Modifier = graphicsLayer { alpha = rise.holds }

/** A pane at a page's foot that comes, and that moves on as what it is there for changes: [of], with which it holds something else, or
 *  [with], at which only its height does. */
@Composable
fun Modifier.rises(rise: Rise, of: Any?, with: Any?): Modifier {
    val brim = LocalBrim.current
    val on = LocalOnPage.current
    val ground = paint.ground
    rise.Clock()
    // Behind the page's foot while it comes from below, and on its own ground while it comes from above.
    return graphicsLayer { clip = true; shape = OverFoot }.layout { m, c ->
        val p = m.measure(c)
        layout(p.width, p.height) {
            // A page that goes has said where it stood.
            val y = coordinates?.takeIf { on?.leaving?.invoke() != true }?.positionInRoot()?.y?.let { rise.placed(it + RIM.toPx(), brim, of, with) } ?: 0f
            p.place(0, y.roundToInt())
        }
    }.drawBehind { if (rise.off < 0) drawRect(ground, Offset(0f, size.height - 1), Size(size.width, 1 - rise.off)) }
}

/** Nothing is seen under its own foot, and everything over it. */
private object OverFoot : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density) = Outline.Rectangle(Rect(0f, -100_000f, size.width, size.height))
}

/** What is there with a cut, and comes as a page does. */
@Composable
fun Modifier.comes(): Modifier {
    val t = remember { Animatable(0f) }
    LaunchedEffect(Unit) { t.animateTo(1f, Moves.of(Tokens.Motion.Come)) }
    return graphicsLayer { alpha = t.value }
}

/** What was in the pane at the foot and comes into the talk goes up from there. */
@Composable
fun Modifier.lifted(yes: Boolean): Modifier {
    val lifts = remember { yes }
    if (!lifts) return this
    val brim = LocalBrim.current
    val t = remember { Animatable(0f) }
    var y by remember { mutableFloatStateOf(Float.NaN) }
    LaunchedEffect(Unit) { t.animateTo(1f, Moves.of(Tokens.Motion.Page)) }
    return onPlaced { y = it.positionInRoot().y }.graphicsLayer {
        val from = (brim.top - y).takeIf { !it.isNaN() }?.coerceIn(0f, 400.dp.toPx()) ?: 0f
        translationY = from * (1 - t.value)
        alpha = (t.value / 0.3f).coerceAtMost(1f)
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
