package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.semantics.Role
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** Whether the system has enlarged the text so far that a line no longer holds what it was drawn
 *  for: then a title may wrap, and what stands beside it may go under it. */
val enlarged: Boolean
    @Composable get() = LocalDensity.current.fontScale > 1.15f

/** Whether the page is narrower than it was drawn: a folded phone, or a pane of an unfolded one,
 *  of some 345 dp. Then a title may wrap, and a note says less. */
val LocalNarrow = compositionLocalOf { false }

/** A page or a pane, which knows how wide it is. */
@Composable
fun Page(content: @Composable () -> Unit) = BoxWithConstraints {
    CompositionLocalProvider(LocalNarrow provides (maxWidth < 380.dp), content = content)
}

/** A session in a list (docs/design, *Agents*): its sign and title with its [age], one line of
 *  what it wants or last said, and where it runs, the machine by seal and name. 72 high. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SessionLines(
    sign: Sign,
    title: String,
    age: String,
    said: String,
    machine: String,
    place: String,
    account: String,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val p = paint
    Lines(modifier.fillMaxWidth().press(onClick = onClick), foot = 13.dp, hang = true) {
        val large = enlarged
        val narrow = LocalNarrow.current
        Line(Modifier.step(Guide.Above), sign = { SignMark(sign) }, end = { Words(age, color = p.textDim) }) {
            Words(title, strong = true, lines = if (large || narrow) 2 else 1)
        }
        Line(Modifier.step(20.dp)) {
            Words(said, color = when (sign) { Sign.NeedsYou -> p.attention; Sign.Failed -> p.bad; else -> p.textSoft }, lines = if (large || narrow && sign == Sign.NeedsYou) 2 else 1)
        }
        Line(Modifier.step(24.dp), end = if (large) null else ({ Words(account, color = p.textDim) })) {
            val where = @Composable {
                Row {
                    Seal(machine, 18.dp, Modifier.padding(start = Guide.Bearing).beside().alignByBaseline())
                    Spacer(Modifier.width(7.dp))
                    Words(machine, Modifier.alignByBaseline(), color = p.textSoft)
                }
            }
            // Two letters' width between the machine and what it works on.
            if (large) FlowRow(horizontalArrangement = Arrangement.spacedBy(17.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                where()
                Words(place, color = p.textDim)
                Words(account, color = p.textDim)
            } else Row {
                Box(Modifier.alignByBaseline()) { where() }
                Words(place, Modifier.padding(start = 17.dp).weight(1f).alignByBaseline(), color = p.textDim)
            }
        }
    }
}

/** Something to do or to open, in the one form for it: an [icon] on the signs' line, a word, and
 *  at the right a quiet [note] of what it will do, with an arrow when it [leads] somewhere. 48
 *  high; pink when it destroys. Without an icon it stands under those that have one, unless it does
 *  not [hang]. */
@Composable
fun Act(name: String, note: String = "", icon: String? = null, modifier: Modifier = Modifier, leads: Boolean = false, bad: Boolean = false, enabled: Boolean = true, hang: Boolean = true, onClick: () -> Unit) {
    val p = paint
    Lines(modifier.fillMaxWidth().press(enabled = enabled, onClick = onClick), foot = 19.dp, hang = hang) {
        Line(
            Modifier.step(29.dp),
            sign = icon?.let { { GlyphSign(it, if (bad) p.bad else p.textSoft) } },
            end = {
                Row {
                    Words(note, Modifier.alignByBaseline(), color = p.textDim)
                    if (leads) Glyph("next", p.textDim, Modifier.padding(start = 12.dp, end = Guide.Bearing).beside().alignByBaseline())
                }
            },
        ) { Words(name, color = if (bad) p.bad else if (enabled) p.text else p.textDim) }
    }
}

/** What a page of the tabs begins with: the dial of the account nearest to the end of its five
 *  hours, the name, and that window as a number. [used] is null while no account's is known. */
@Composable
fun PageTop(used: Float?, account: String, openAccounts: () -> Unit) {
    val p = paint
    Lines(Modifier.press("Claude accounts", enabled = used != null, onClick = openAccounts), foot = 15.dp) {
        // 80 on the page, whose content begins 46 down.
        Line(
            Modifier.step(34.dp),
            broad = true,
            sign = { Dial(used ?: 0f, 40.dp) },
            end = used?.let {
                {
                    Row(Modifier.semantics(mergeDescendants = true) { contentDescription = "$account: ${(it * 100).roundToInt()}% of five hours used" }) {
                        Words("5h ", color = p.textDim)
                        Words("${(it * 100).roundToInt()}%")
                    }
                }
            },
        ) { Wordmark(Modifier.padding(start = Guide.Bearing)) }
    }
}

/** The head of a page one goes into: the way back, and the page's own word with its [name]; at its end
 *  what [end] says. 50 high; it stays while the page moves under it. */
@Composable
fun PageHead(name: String, pane: Pane? = null, back: () -> Unit, end: (@Composable () -> Unit)? = null) = Box {
    val p = paint
    Lines(foot = 16.dp) {
        Line(Modifier.step(34.dp), sign = { GlyphSign("back", p.text) }, end = end) {
            Row {
                if (pane != null && LocalHindi.current) {
                    HindiInLine(pane.hindi, p.text, Modifier.padding(start = Guide.Bearing).alignByBaseline())
                    Spacer(Modifier.width(11.dp))
                }
                Words(name, Modifier.alignByBaseline(), strong = true)
            }
        }
    }
    Box(Modifier.size(64.dp, 50.dp).press("Back", onClick = back).semantics { contentDescription = "Back" })
}

/** What was said of something just done, on `surface` over the foot of the page. */
@Composable
fun Notices(state: SnackbarHostState, modifier: Modifier = Modifier) = SnackbarHost(state, modifier) { data ->
    Lines(Modifier.background(paint.surface), foot = 16.dp) {
        Line(Modifier.step(28.dp)) { Words(data.visuals.message, color = paint.textSoft, lines = 4) }
    }
}

/** The block a terminal's cursor is, where the next letter goes: 8 by 16 at the size drawn. Behind
 *  the text, so that a letter under it is still read. It does not blink. */
private fun Modifier.cursor(layout: TextLayoutResult?, at: Int, color: Color): Modifier = drawBehind {
    val one = 1.sp.toPx()
    val i = layout?.let { at.coerceIn(0, it.layoutInput.text.length) } ?: 0
    val x = layout?.getCursorRect(i)?.left ?: 0f
    val baseline = layout?.let { it.getLineBaseline(it.getLineForOffset(i)) } ?: (15 * one)
    drawRect(color, Offset(x + Guide.Bearing.toPx(), baseline - 13 * one), Size(8 * one, 16 * one))
}

/** The line a person writes on: their text with the block cursor, [hint] while it is empty. It
 *  goes on under itself for [lines] and then scrolls. [shown] and [cursorAt] are for words that are
 *  being heard and are not in the text yet. */
@Composable
fun Writing(
    value: TextFieldValue,
    onValue: (TextFieldValue) -> Unit,
    hint: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    lines: Int = 6,
    /** The one place a page waits for words at: its cursor is crimson also while nobody writes. */
    waits: Boolean = true,
    shown: VisualTransformation = VisualTransformation.None,
    cursorAt: Int = value.selection.end,
    empty: (@Composable () -> Unit)? = null,
) {
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    var here by remember { mutableStateOf(false) }
    val cursor = if (here || waits) paint.place else paint.ruleStrong
    val high = with(LocalDensity.current) { (20.sp * lines).toDp() }
    Box(modifier.heightIn(max = high).verticalScroll(rememberScrollState())) {
        BasicTextField(
            value = value,
            onValueChange = onValue,
            readOnly = !enabled,
            visualTransformation = shown,
            textStyle = Type.Text.copy(color = paint.text),
            cursorBrush = SolidColor(Color.Transparent),
            onTextLayout = { layout = it },
            modifier = Modifier.fillMaxWidth().onFocusChanged { here = it.isFocused },
            decorationBox = { inner ->
                Box(Modifier.fillMaxWidth().cursor(layout, cursorAt, cursor)) {
                    // 16 from the cursor's left edge, as drawn.
                    if (layout?.layoutInput?.text?.isEmpty() != false) Box(Modifier.padding(start = 16.dp * grown)) { empty?.invoke() ?: Words(hint, color = paint.textDim) }
                    inner()
                }
            },
        )
    }
}

/** The sheet that lies closed at the foot of a page and is drawn up from there (docs/design, *The
 *  new-session line*): closed, its border shows with its [line] under it. A tap on it or a
 *  drag upwards brings the rest, the edge under the finger; a drag down, a tap beside it or back lets
 *  it down again. [line] and [body] are told how far it is open, 0 to 1; [body] is there only while
 *  some of it shows. [opened] is called once it stands open by a tap. */
@Composable
fun BoxScope.Rising(open: Boolean, onOpen: (Boolean) -> Unit, label: String, opened: () -> Unit = {}, line: @Composable (Float) -> Unit, body: @Composable ColumnScope.() -> Unit) {
    val p = paint
    val s = shapes()
    val scope = rememberCoroutineScope()
    val one = LocalDensity.current.density
    val closed = with(LocalDensity.current) { (RISING * grown).roundToPx() }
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
                    }
                }
                .draggable(
                    rememberDraggableState { d -> scope.launch { up.snapTo((up.value - d).coerceIn(0f, if (most > 0f) most else Float.MAX_VALUE)) } },
                    Orientation.Vertical,
                    onDragStarted = { dragged = true },
                    onDragStopped = { speed ->
                        val fast = 900 * one
                        onOpen(if (speed < -fast) true else if (speed > fast) false else up.value > most * if (open) 0.7f else 0.3f)
                        dragged = false
                    },
                ),
        ) {
            Column {
                Box(Modifier.height(RISING * grown).fillMaxWidth().press(if (open) "Close it" else label) { if (open) onOpen(false) else { onOpen(true); opened() } }) { line(far) }
                if (shows) Column(content = body)
            }
        }
    }
}

/** How much of a [Rising] sheet shows while it is closed, and how far down its border lies. */
val RISING = 64.dp
private val RIM = 14.dp

/** The line a new session's sheet hangs from, and all of it that shows while it is closed: the arrow
 *  that says which way it goes, its name, and the [machine] it would start on, which steps aside as
 *  the sheet opens ([far]) and says it in full. */
@Composable
fun NewSessionLine(machine: String, far: Float) {
    val p = paint
    val large = enlarged
    Lines {
        Line(Modifier.step(47.dp), sign = { Glyph("down", p.text, Modifier.rotate(180f * (1 - far))) }, end = if (far == 1f) null else ({
            Row(Modifier.alpha(1 - far)) {
                Seal(machine, 18.dp, Modifier.beside().alignByBaseline())
                if (!large) Words(machine, Modifier.padding(start = 7.dp).widthIn(max = 110.dp).alignByBaseline(), color = p.textDim)
            }
        })) {
            Row {
                if (LocalHindi.current) {
                    HindiInLine(Pane.NewSession.hindi, p.text, Modifier.padding(start = Guide.Bearing).alignByBaseline())
                    Spacer(Modifier.width(11.dp))
                }
                Words("new session", Modifier.alignByBaseline(), strong = true)
            }
        }
    }
}

/** A sheet from below with the page's two borders and corners; the page behind it dims to 28%. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val p = paint
    val s = shapes()
    val foot = maxOf(36.dp, WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 8.dp)
    ModalBottomSheet(
        onDismissRequest = dismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = RectangleShape,
        containerColor = p.shade,
        contentColor = p.text,
        tonalElevation = 0.dp,
        scrimColor = p.ground.copy(alpha = 0.72f),
        dragHandle = null,
        contentWindowInsets = { WindowInsets(0) },
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .drawWithCache {
                    val n = leaves(size.width.toDp())
                    onDrawWithContent {
                        val top = 20.dp.toPx()
                        val bottom = size.height - foot.toPx()
                        drawRect(p.ground, Offset(0f, top), Size(size.width, bottom - top))
                        drawContent()
                        border(s, p, top, n, null, down = true)
                        border(s, p, bottom, n, null, down = false)
                    }
                }
                .padding(top = 26.dp, bottom = foot + 6.dp),
            content = content,
        )
    }
}

/** A quiet word to touch; of several, the one that is [on] is bright. */
@Composable
fun Quiet(word: String, label: String? = null, modifier: Modifier = Modifier, on: Boolean = false, onClick: () -> Unit) =
    Words(word, modifier.press(label, onClick = onClick), color = if (on) paint.text else paint.textDim, strong = on)

/** How much an [Ask]ed word does: the one act of a page or sheet, another act, one that cannot be undone,
 *  and that one where it is asked for the second time. */
enum class Weight { Main, Less, End, Sure }

/** What does something: a word behind the prompt's chevron (docs/design, *Acts*). The [Weight.Main] one is a
 *  line to write on from edge to edge, with a cursor that waits and a quiet [hint] of what it will do.
 *  Pressed it lies on a ground; while it [works] the wheel turns in the chevron's place; what is not
 *  [enabled] is dim, and the main one's edge is dashed. 48 high to touch, 56 the main one. */
@Composable
fun Ask(word: String, weight: Weight = Weight.Less, hint: String = "", works: Boolean = false, enabled: Boolean = true, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val p = paint
    val main = weight == Weight.Main
    val touches = remember { MutableInteractionSource() }
    val pressed by touches.collectIsPressedAsState()
    val ink = when {
        !enabled -> p.textDim
        works -> p.textSoft
        weight == Weight.End || weight == Weight.Sure -> p.bad
        else -> p.text
    }
    val ground = when {
        !enabled -> Color.Transparent
        main -> if (pressed) p.rule else p.surface
        weight == Weight.Sure && !works -> if (pressed) lerp(p.badWash, p.bad, 0.34f) else p.badWash
        else -> if (pressed) p.rule else Color.Transparent
    }
    val sign = @Composable { if (works) SignMark(Sign.Works) else GlyphSign("prompt", ink) }
    val touch = Modifier.clickable(touches, indication = null, enabled = enabled && !works, role = Role.Button, onClick = onClick)
    if (main) {
        Lines(
            modifier.then(touch).drawBehind {
                drawRect(ground)
                val y = 0.5.dp.toPx()
                if (enabled) drawRect(p.textSoft, size = Size(size.width, 1.dp.toPx()))
                else drawLine(p.ruleStrong, Offset(0f, y), Offset(size.width, y), 1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 4.dp.toPx())))
            },
            foot = 23.dp,
        ) {
            Line(Modifier.step(33.dp), sign = sign, end = if (hint.isEmpty()) null else ({ Words(hint, color = p.textDim) })) {
                Row {
                    Words(word, Modifier.alignByBaseline(), color = ink, strong = true)
                    if (enabled && !works) Box(Modifier.alignByBaseline().padding(start = 7.dp).width(8.dp).cursor(null, 0, p.text)) { Words("") }
                }
            }
        }
        return
    }
    // The ground is 32 high in a target of 48.
    Box(modifier.height(48.dp * grown).then(touch).drawBehind { val h = 34.dp.toPx() * grown(); drawRect(ground, Offset(0f, (size.height - h) / 2), Size(size.width, h)) }, contentAlignment = Alignment.CenterStart) {
        Row(Modifier.padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(Guide.Text - Guide.Margin - Guide.Bearing).centredOn(Guide.Sign - Guide.Margin)) { sign() }
            Words(word, color = ink, strong = weight == Weight.Sure)
        }
    }
}

/** Acts beside one another, or under where they do not fit, their chevrons beginning on the signs' line. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Acts(modifier: Modifier = Modifier, content: @Composable () -> Unit) =
    FlowRow(modifier.fillMaxWidth().padding(start = Guide.Margin, end = Guide.Right), horizontalArrangement = Arrangement.spacedBy(12.dp)) { content() }

/** Asks before what cannot be taken back, in a sheet: what it does, the way out, and it in pink. */
@Composable
fun AsksFirst(what: String, why: String, keep: String, go: String, dismiss: () -> Unit, then: () -> Unit) = Sheet(dismiss) {
    Lines(foot = 15.dp, hang = true) {
        Line(Modifier.step(34.dp), sign = { GlyphSign("close", paint.bad) }) { Words(what, strong = true) }
        Line(Modifier.step(20.dp)) { Words(why, color = paint.textSoft, lines = MANY) }
    }
    Acts(Modifier.padding(bottom = 16.dp)) {
        Ask(keep, onClick = dismiss)
        Ask(go, Weight.Sure, onClick = then)
    }
}

/** What can be changed, in the one form for it: its icon on the signs' line, its name, its value,
 *  and an arrow. 48 high. */
@Composable
fun Pick(icon: String, name: String, value: String, seal: String? = null, onClick: () -> Unit) {
    val p = paint
    Lines(Modifier.press("Change it", onClick = onClick), foot = 15.dp) {
        Line(Modifier.step(25.dp), sign = { GlyphSign(icon) }, end = {
            Row {
                if (seal != null) Seal(seal, 18.dp, Modifier.beside().alignByBaseline())
                Words(value, Modifier.padding(start = 8.dp).alignByBaseline())
                Glyph("down", p.textDim, Modifier.padding(start = 12.dp, end = Guide.Bearing).beside().alignByBaseline())
            }
        }) { Words(name, color = p.textDim) }
    }
}

/** One of several in a sheet: the chosen one has the crimson leaf. */
@Composable
fun OneOf(name: String, note: String, chosen: Boolean, onClick: () -> Unit) {
    val p = paint
    Lines(Modifier.press("Choose it", enabled = !chosen, onClick = onClick), foot = if (note.isEmpty()) 19.dp else 13.dp, hang = true) {
        Line(Modifier.step(if (note.isEmpty()) 29.dp else 23.dp), sign = if (chosen) ({ SignMark(Sign.Here) }) else null) {
            Words(name, color = if (chosen) p.text else p.textSoft, strong = chosen)
        }
        if (note.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(note, color = p.textDim, lines = 3) }
    }
}
