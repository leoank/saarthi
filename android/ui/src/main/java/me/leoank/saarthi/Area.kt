package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.LastBaseline
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What a place is for: the words of the area over the tabs, and the sheet that rises from it. [key]
 *  tells one from another, and [deep] is how far from its tab the place is. What is not [enabled] is dim, does not
 *  open, and [why] says why. */
class Deed(
    val key: String,
    val words: Pane,
    val label: String,
    val deep: Int = 0,
    val enabled: Boolean = true,
    /** The icon of the act, in the tile over it. */
    val sign: String = "plus",
    val why: String = "",
    val body: @Composable ColumnScope.(Rising) -> Unit,
)

/** What a sheet's content is given: where the person writes, focused once it stands open by a tap,
 *  and how it is let down. */
class Rising(val focus: FocusRequester, val close: () -> Unit)

/** The one clock of a change of tab: by [at] the garland is on its way along the border, and by
 *  [look] the words of the area over the tabs go the same way. It can be turned at any moment, and
 *  goes on from where it is. */
class Passing(tab: Int) {
    private val clock = Animatable(tab.toFloat())
    /** Where the garland is, in tabs. */
    val at: Float get() = clock.value
    var from by mutableIntStateOf(tab)
        private set
    var to by mutableIntStateOf(tab)
        private set
    private var start = tab.toFloat()
    /** How the word that goes was seen as it began to go. */
    private var seen = Pair(1f, 0f)

    suspend fun go(tab: Int) {
        val word = if (look(to).first > 0f) to else from
        seen = look(word)
        start = clock.value
        from = word
        to = tab
        clock.animateTo(tab.toFloat(), tween(PASS))
    }

    /** How strong a tab's words are, 0 to 1, and how far beside their place, in the way they go. One
     *  is gone before the other comes, so that no two are ever read over each other. */
    fun look(tab: Int): Pair<Float, Float> {
        val t = if (start == to.toFloat()) 1f else ((at - start) / (to - start)).coerceIn(0f, 1f)
        val way = if (to > start) 1 else -1
        return when (tab) {
            to -> if (from == to) Pair(seen.first + (1 - seen.first) * t, seen.second * (1 - t)) else Pair((2.2f * t - 1.2f).coerceAtLeast(0f), way * (1 - t))
            from -> Pair(seen.first * (1 - 2.2f * t).coerceAtLeast(0f), seen.second - way * t)
            else -> Pair(0f, 0f)
        }
    }
}

private const val PASS = 260

/** How far the words go. */
private val WAY = 24.dp

/** A page and, under it over the tabs, the area that carries what the place is for (docs/design, *The
 *  area over the tabs*). There is one area: its border and its ground stay while the tabs change, and
 *  the words in it pass. [deeds] has one for each tab, or null where the place has its own: a session,
 *  whose prompt is there, or a shell. It steps aside while something else on the page is written in.
 *  [opened] is what it is open for, kept by the caller, as the page is built anew when the phone is folded. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Area(deeds: List<Deed?>, tab: Int, passing: Passing, opened: MutableState<String?>, content: @Composable () -> Unit) {
    val deed = deeds[tab]
    val here = "$tab/${deed?.key}"
    val open = opened.value == here
    LaunchedEffect(here) { if (!open) opened.value = null }
    val there = deed != null && (open || !WindowInsets.isImeVisible)
    Box(Modifier.fillMaxSize().then(if (deed != null) Modifier.imePadding() else Modifier)) {
        // What lies behind the open sheet is behind it for a screen reader too.
        Box(Modifier.fillMaxSize().padding(bottom = if (there) RISING * grown else 0.dp).then(if (open) Modifier.clearAndSetSemantics {} else Modifier)) { content() }
        if (there) Edge(deeds, tab, passing, open) { opened.value = if (it) here else null }
    }
}

/** The area itself: the edge of the sheet that lies closed at the foot of the page and is drawn up
 *  from there. A tap on it or a drag upwards brings the rest, the edge under the finger; a drag down, a
 *  tap beside it or back lets it down again. */
@Composable
private fun BoxScope.Edge(deeds: List<Deed?>, tab: Int, passing: Passing, open: Boolean, onOpen: (Boolean) -> Unit) {
    val p = paint
    val s = shapes()
    val scope = rememberCoroutineScope()
    val one = LocalDensity.current.density
    val closed = with(LocalDensity.current) { (RISING * grown).roundToPx() }
    val ready = deeds[tab]?.enabled == true
    var high by remember { mutableIntStateOf(0) }
    // How many pixels more than the line show.
    val up = remember { Animatable(0f) }
    var dragged by remember { mutableStateOf(false) }
    val most = (high - closed).coerceAtLeast(0).toFloat()
    val far = if (most == 0f) 0f else (up.value / most).coerceIn(0f, 1f)
    // It follows its own height too: a longer prompt, the keyboard.
    LaunchedEffect(open, most, dragged) {
        if (dragged || open && most == 0f) return@LaunchedEffect
        up.animateTo(if (open) most else 0f, tween(220))
    }
    BackHandler(enabled = open) { onOpen(false) }
    val shows = open || dragged || up.value > 0f
    // The tab it was opened on: its content goes down with it when another is chosen meanwhile.
    val of = remember { intArrayOf(tab) }
    if (!shows) of[0] = tab
    // A tap is for writing; a drag may be for a look only.
    var write by remember { mutableStateOf(false) }
    val rising = remember { Rising(FocusRequester()) { onOpen(false) } }
    val away = LocalFocusManager.current
    LaunchedEffect(open) {
        if (!open) away.clearFocus()
        else if (write) {
            delay(240)
            runCatching { rising.focus.requestFocus() }
        }
        write = false
    }
    if (shows) Box(
        Modifier.matchParentSize().drawBehind { drawRect(p.ground.copy(alpha = 0.72f * far)) }
            .then(if (open) Modifier.clickable(remember { MutableInteractionSource() }, indication = null, onClickLabel = "Close it") { onOpen(false) } else Modifier),
    )
    // What is not up yet is under the page's foot, not over it.
    Box(Modifier.matchParentSize().clipToBounds()) {
        Column(
            Modifier
                .fillMaxWidth()
                .layout { m, c ->
                    val sheet = m.measure(c.copy(minHeight = 0, maxHeight = (c.maxHeight - 32.dp.roundToPx()).coerceAtLeast(closed)))
                    if (shows) high = sheet.height
                    layout(c.maxWidth, c.maxHeight) { sheet.place(0, c.maxHeight - closed - up.value.coerceAtMost((sheet.height - closed).coerceAtLeast(0).toFloat()).roundToInt()) }
                }
                .drawWithCache {
                    val n = leaves(size.width.toDp())
                    // Closed it lies close over the page's own border, and is the quieter of the two.
                    val k = 0.4f + 0.6f * far
                    val q = p.copy(leaves = p.leaves.map { lerp(p.ground, it, k) }, corner = lerp(p.ground, p.corner, k), ruleStrong = lerp(p.ground, p.ruleStrong, k))
                    onDrawBehind {
                        drawRect(p.shade)
                        drawRect(p.ground, Offset(0f, RIM.toPx()), size)
                        border(s, q, RIM.toPx(), n, null, down = true)
                        // The tile in its middle: an edge brighter than any other here, with the act's icon in it.
                        val at = Offset(size.width / 2, RIM.toPx())
                        val h = TILE.toPx() / 2
                        drawRect(p.ground, Offset(at.x - h - 5.dp.toPx(), at.y - h), Size(2 * h + 10.dp.toPx(), 2 * h))
                        drawRect(if (ready || open) lerp(p.ground, p.textSoft, 0.8f) else q.ruleStrong, Offset(at.x - h, at.y - h), Size(2 * h, 2 * h), style = Stroke(1.dp.toPx()))
                    }
                }
                .draggable(
                    rememberDraggableState { d -> scope.launch { up.snapTo((up.value - d).coerceIn(0f, if (most > 0f) most else Float.MAX_VALUE)) } },
                    Orientation.Vertical,
                    enabled = ready || open,
                    onDragStarted = { dragged = true },
                    onDragStopped = { speed ->
                        val fast = 900 * one
                        onOpen(if (speed < -fast) true else if (speed > fast) false else up.value > most * if (open) 0.7f else 0.3f)
                        dragged = false
                    },
                ),
        ) {
            Column {
                Box(
                    Modifier.height(RISING * grown).fillMaxWidth()
                        .press(if (open) "Close it" else deeds[tab]?.label, enabled = ready || open) { if (open) onOpen(false) else { onOpen(true); write = true } },
                ) {
                    Box(Modifier.fillMaxWidth().padding(top = RIM - 8.dp), contentAlignment = Alignment.TopCenter) {
                        Glyph(deeds[tab]?.sign ?: "plus", if (ready) p.text else p.textDim, Modifier.graphicsLayer { alpha = 1 - far })
                        Glyph("down", p.text, Modifier.graphicsLayer { alpha = far })
                    }
                    for (w in listOf(passing.from, passing.to).distinct()) key(w) {
                        val d = deeds[w]
                        if (d != null) Box(Modifier.graphicsLayer { val (strong, beside) = passing.look(w); alpha = strong; translationX = beside * WAY.toPx() }) { Said(d, far) }
                    }
                }
                if (shows) deeds[of[0]]?.let { d -> key(d.key) { Column { d.body(this, rising) } } }
            }
        }
    }
}

/** A deed's words under its tile: नव सत्र, *new session*. In a place that is deeper in a tab they pass as between tabs. */
@Composable
private fun Said(deed: Deed, far: Float) = AnimatedContent(
    deed, contentKey = { it.key },
    transitionSpec = {
        val way = if (targetState.deep >= initialState.deep) 1 else -1
        (fadeIn(tween(PASS / 2, PASS / 2)) + slideInHorizontally(tween(PASS)) { way * it / 7 }) togetherWith (fadeOut(tween(PASS / 2)) + slideOutHorizontally(tween(PASS)) { -way * it / 7 })
    },
    label = "deed",
) { d ->
    val p = paint
    val ink = if (d.enabled) p.text else p.textDim
    Lines {
        Row(Modifier.step(51.dp).fromMiddle(far)) {
            if (LocalHindi.current) {
                HindiInLine(d.words.hindi, ink, Modifier.padding(start = Guide.Bearing).alignByBaseline())
                Spacer(Modifier.width(11.dp))
            }
            Words(d.words.english, Modifier.alignByBaseline(), color = ink, strong = true)
            if (!d.enabled) Words(d.why, Modifier.padding(start = 12.dp).alignByBaseline(), color = p.textDim)
        }
    }
}

/** In the middle of the page while the sheet is closed, and at its margin as the head of the open one. */
private fun Modifier.fromMiddle(far: Float): Modifier = layout { m, c ->
    val p = m.measure(c.copy(minWidth = 0))
    val base = p[FirstBaseline]
    layout(c.maxWidth, p.height, mapOf(FirstBaseline to base, LastBaseline to p[LastBaseline])) { p.place(lerp((c.maxWidth - p.width) / 2f, (Guide.Margin - Guide.Bearing).toPx(), far).roundToInt(), 0) }
}

/** A machine by its seal and, where there is room, its name. */
@Composable
fun On(machine: String) = Row {
    Seal(machine, 18.dp, Modifier.beside().alignByBaseline())
    if (!enlarged) Words(machine, Modifier.padding(start = 7.dp).widthIn(max = 110.dp).alignByBaseline(), color = paint.textDim)
}

/** The pane at a session's foot comes up from where the area over the tabs was, as a page is entered. */
@Composable
fun Modifier.rises(): Modifier {
    val up = remember { Animatable(0f) }
    LaunchedEffect(Unit) { up.animateTo(1f, tween(PASS)) }
    // What the area and the tabs under it took.
    val from = with(LocalDensity.current) { ((RISING + 50.dp) * grown).toPx() }
    // Behind the page's foot while it comes.
    return drawWithContent { clipRect { this@drawWithContent.drawContent() } }
        .graphicsLayer { translationY = (1 - up.value) * (size.height - from).coerceAtLeast(0f) }
}

/** How much of the sheet shows while it is closed, and how large the tile in its border is. */
private val RISING = 68.dp
private val TILE = 26.dp
