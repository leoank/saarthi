package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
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
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** The sheets that are up, in the app's own window (ADR-0118). */
class Sheets internal constructor() { internal val up = mutableStateListOf<Raised>() }

private val LocalSheets = staticCompositionLocalOf<Sheets> { error("a sheet needs a SheetHost around it") }

/** One sheet, as whoever asked for it last said it. It outlives them for as long as it takes to go. */
internal class Raised(locals: CompositionLocalContext, dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    var locals by mutableStateOf(locals)
    var dismiss by mutableStateOf(dismiss)
    var content by mutableStateOf(content)
    var goes by mutableStateOf(false)
    /** Where its border is now, in the window's pixels, and how much of it is there, 0 to 1. */
    var line = Float.NaN
    var there = 0f
    /** The same two as it began to come or to go; no line is the pane's under it. */
    var from = Float.NaN
    var was = 0f
}

/** What is over the app's pages: the sheets that anything in [content] raises. */
@Composable
fun SheetHost(notices: SnackbarHostState, content: @Composable () -> Unit) {
    val sheets = remember { Sheets() }
    CompositionLocalProvider(LocalSheets provides sheets, LocalBrim provides remember { Brim() }) {
        Box(Modifier.fillMaxSize()) {
            // What lies under one is not there for a screen reader.
            Box(Modifier.fillMaxSize().then(if (sheets.up.any { !it.goes }) Modifier.clearAndSetSemantics {} else Modifier)) { content() }
            // By themselves, after the pages: as a phone is unfolded a page moves to another place on the screen, and what it had given a sheet to
            // hold was made anew in the middle of that, which ended the app.
            SubcomposeLayout(Modifier.fillMaxSize()) { c ->
                val all = subcompose(Unit) { sheets.up.forEachIndexed { i, r -> key(r) { Standing(r, under = sheets.up.getOrNull(i - 1)) { sheets.up.remove(r) } } } }.map { it.measure(c) }
                layout(c.maxWidth, c.maxHeight) { for (one in all) one.place(0, 0) }
            }
            // What the page under them says at its foot or its head lies under them: that a fork was refused, for one.
            if (sheets.up.any { !it.goes }) Notices(notices, Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 8.dp))
        }
    }
}

/** A sheet with the page's two borders and corners; the page behind it dims to 28%. Its border comes from where the one of
 *  the pane at the page's foot stands, or of the sheet whose place it takes, and goes back there. */
@Composable
fun Sheet(dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val sheets = LocalSheets.current
    val locals = currentCompositionLocalContext
    val away = LocalFocusManager.current
    val r = remember { Raised(locals, dismiss, content) }
    r.locals = locals
    r.dismiss = dismiss
    r.content = content
    DisposableEffect(r) {
        away.clearFocus()
        sheets.up.lastOrNull { it.goes }?.let { r.from = it.line; r.was = it.there; sheets.up.remove(it) }
        sheets.up += r
        onDispose {
            r.from = r.line
            r.was = r.there
            r.goes = true
            away.clearFocus()
        }
    }
}

@Composable
private fun Standing(r: Raised, under: Raised?, gone: () -> Unit) {
    val p = paint
    val s = shapes()
    val brim = LocalBrim.current
    val scope = rememberCoroutineScope()
    val t = remember(r.goes) { Animatable(0f) }
    // How far a finger has it down.
    val pull = remember { Animatable(0f) }
    LaunchedEffect(t) { t.animateTo(1f, Moves.of(Tokens.Motion.Sheet)); if (r.goes) gone() }
    if (!r.goes) BackHandler { r.dismiss() }
    val foot = maxOf(36.dp, WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 8.dp)
    val clock = WindowInsets.statusBars.getTop(LocalDensity.current)
    val fast = 900 * LocalDensity.current.density
    var high by remember { mutableStateOf(0) }
    fun let(speed: Float) {
        val go = pull.value > 0 && (speed > fast || speed > -fast && pull.value > high * 0.3f)
        if (go) r.dismiss()
        // Also if whoever holds it keeps it.
        if (!go || !r.goes) scope.launch { pull.animateTo(0f, Moves.of(Tokens.Motion.Sheet)) }
    }
    val inner = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset =
                if (pull.value > 0 && available.y < 0) pulled(available.y) else Offset.Zero
            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset =
                if (source == NestedScrollSource.UserInput && available.y > 0) pulled(available.y) else Offset.Zero
            override suspend fun onPreFling(available: Velocity): Velocity = if (pull.value > 0) { let(available.y); available } else Velocity.Zero
            private fun pulled(by: Float): Offset {
                val to = (pull.value + by).coerceAtLeast(0f)
                val took = to - pull.value
                scope.launch(start = kotlinx.coroutines.CoroutineStart.UNDISPATCHED) { pull.snapTo(to) }
                return Offset(0f, took)
            }
        }
    }
    fun strength() = lerp(r.was, if (r.goes) 0f else 1f, t.value).also { r.there = it }
    val layer = rememberGraphicsLayer()
    // Where it stands, its left and its top.
    val at = remember { mutableStateOf(Offset.Zero) }
    Box(Modifier.fillMaxSize().then(if (r.goes) Modifier.clearAndSetSemantics {} else Modifier)) {
        Box(
            Modifier.matchParentSize().drawBehind { drawRect(p.ground.copy(alpha = 0.72f * strength())) }
                .then(if (r.goes) Modifier else Modifier.clickable(remember { MutableInteractionSource() }, indication = null, onClickLabel = "Close it") { r.dismiss() }),
        )
        Box(Modifier.matchParentSize().imePadding().drawWithContent { drawContent(); if (r.goes) translate(at.value.x, at.value.y) { drawLayer(layer) } }) {
            Column(
                Modifier
                    .layout { m, c ->
                        val pane = m.measure(c.copy(minWidth = 0, maxWidth = minOf(c.maxWidth, 640.dp.roundToPx()), minHeight = 0, maxHeight = (c.maxHeight - clock).coerceAtLeast(0)))
                        high = pane.height
                        layout(c.maxWidth, c.maxHeight) {
                            val x = (c.maxWidth - pane.width) / 2
                            val y = c.maxHeight - pane.height + pull.value.roundToInt()
                            at.value = Offset(x.toFloat(), y.toFloat())
                            // One that goes is only seen: it is drawn where it was, and is not there for a touch.
                            pane.place(x, if (r.goes) 4 * c.maxHeight else y)
                        }
                    }
                    .semantics { paneTitle = "Sheet" }
                    .nestedScroll(inner)
                    .draggable(
                        rememberDraggableState { d -> scope.launch { pull.snapTo((pull.value + d).coerceAtLeast(0f)) } },
                        Orientation.Vertical, onDragStopped = { let(it) },
                    )
                    .drawWithContent { if (r.goes) layer.record { this@drawWithContent.drawContent() } else drawContent() }
                    .drawWithCache {
                        val n = leaves(size.width.toDp())
                        val head = 20.dp.toPx()
                        val bottom = size.height - foot.toPx()
                        val upper = strip(s, p, head, n, down = true)
                        val lower = strip(s, p, bottom, n, down = false)
                        onDrawWithContent {
                            val stands = at.value.y + head
                            val base = (under?.takeIf { !it.goes }?.line ?: brim.top).let { if (it.isNaN()) at.value.y + bottom else it }
                            val start = if (r.from.isNaN()) base else r.from
                            r.line = if (r.goes) lerp(start, base, t.value) else lerp(start, stands, t.value)
                            // Over its own edge while it begins higher.
                            val top = r.line - at.value.y
                            drawRect(p.shade, Offset(0f, top - head), Size(size.width, size.height - top + head))
                            // Over the pane it comes from, what that holds goes under the ground, and comes from under it.
                            val pane = (base - at.value.y).coerceIn(top.coerceAtMost(bottom), bottom)
                            drawRect(p.ground, Offset(0f, top), Size(size.width, pane - top))
                            drawRect(p.ground.copy(alpha = (r.there / 0.35f).coerceAtMost(1f)), Offset(0f, pane), Size(size.width, bottom - pane))
                            clipRect(top = top) { this@onDrawWithContent.drawContent() }
                            with(upper) { draw(top) }
                            with(lower) { draw(bottom) }
                        }
                    }
                    .padding(top = 26.dp, bottom = foot + 6.dp)
                    .graphicsLayer { val k = strength(); alpha = k; translationY = 24.dp.toPx() * (1 - k) }
                    .fillMaxWidth(),
            ) { CompositionLocalProvider(r.locals) { r.content(this) } }
        }
    }
}
