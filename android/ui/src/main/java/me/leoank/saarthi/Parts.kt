package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.shownText

/** Whether the system has enlarged the text so far that a line no longer holds what it was drawn
 *  for: then a title may wrap, and what stands beside it may go under it. */
val enlarged: Boolean
    @Composable get() = LocalDensity.current.fontScale > 1.15f

/** Whether the page is narrower than it was drawn: a folded phone, or a pane of an unfolded one,
 *  of some 345 dp. Then a title may wrap, and a note says less. */
val LocalNarrow = compositionLocalOf { false }

/** How wide the page is that this stands on. */
val LocalPage = compositionLocalOf { 0.dp }

/** A page of the screen or a pane of it, [wide] by what the screen is and not measured: what it shows is
 *  composed with the rest, so that it can be moved from one place to another when the phone is folded. */
@Composable
fun Page(wide: Dp, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalPage provides wide, LocalNarrow provides (wide < 380.dp), content = content)

/** One of two beside each other on a page; the page itself while it is [alone]. */
@Composable
fun Half(alone: Boolean = false, content: @Composable () -> Unit) = Page(if (alone) LocalPage.current else LocalPage.current / 2, content)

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
    /** The file that it asks about, after what is [said]. */
    file: String = "",
    /** By whom it was begun, on a line of its own, where that is no person and nothing over it says so. */
    by: String = "",
    /** How far it stands under the one that began its family. */
    depth: Int = 0,
    onClick: () -> Unit,
) {
    val p = paint
    // Under the title of the one over it; where there is little width, half as far.
    val step = if (LocalNarrow.current || enlarged) 14.dp else Guide.Text - Guide.Margin
    val deep = depth.coerceAtMost(3)
    val under = if (deep == 0) Modifier else Modifier.drawBehind {
        // From the foot of the row over it to where its own begins, so that the last one's keeps clear of the next sign.
        for (k in 0..<deep) drawRect(p.rule, Offset((Guide.Sign + step * k).toPx(), -13.dp.toPx()), Size(1.dp.toPx(), size.height))
    }.padding(start = step * deep)
    Lines(modifier.fillMaxWidth().press(onClick = onClick).then(under), foot = 13.dp, hang = true) {
        val large = enlarged
        val narrow = LocalNarrow.current
        Line(Modifier.step(Guide.Above), sign = { SignMark(sign) }, end = { Words(age, color = p.textDim) }) {
            Words(title, strong = true, lines = if (large || narrow) 2 else 1)
        }
        Line(Modifier.step(20.dp)) {
            val color = when (sign) { Sign.NeedsYou -> p.attention; Sign.Failed -> p.bad; else -> p.textSoft }
            if (file.isEmpty()) Words(said, color = color, lines = if (large || narrow && sign == Sign.NeedsYou) 2 else 1)
            else Row {
                Words(said, Modifier.alignByBaseline(), color = color)
                if (!large) PathEnd(file, Modifier.padding(start = 17.dp).weight(1f).alignByBaseline(), color)
            }
        }
        if (file.isNotEmpty() && large) Line(Modifier.step(20.dp)) { PathEnd(file, color = p.attention) }
        if (by.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(by, color = p.textDim, lines = if (large) 2 else 1) }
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
            // Without it the wordmark alone would say where the line stands, and what is under it stood lower.
            end = {
                if (used == null) Words("") else Row(Modifier.semantics(mergeDescendants = true) { contentDescription = "$account: ${(used * 100).roundToInt()}% of five hours used" }) {
                    Words("5h ", color = p.textDim)
                    Words("${(used * 100).roundToInt()}%")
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

/** One of several, by value, name and what it means. */
@Composable
fun ChoiceSheet(pane: Pane, english: String, options: List<Triple<String, String, String>>, now: String, dismiss: () -> Unit, pick: (String) -> Unit) = Sheet(dismiss) {
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Headline(pane, Modifier.padding(top = 34.dp, bottom = 10.dp), english = english)
        for ((value, name, note) in options) OneOf(name, note, value == now) { dismiss(); pick(value) }
        Spacer(Modifier.height(16.dp))
    }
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
    keys: KeyboardOptions = KeyboardOptions.Default,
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
            keyboardOptions = keys,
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

/** A sheet from below with the page's two borders and corners; the page behind it dims to 28%. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val p = paint
    val s = shapes()
    val foot = maxOf(36.dp, WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 8.dp)
    // A long one ends below the clock.
    val most = with(LocalDensity.current) { (LocalWindowInfo.current.containerSize.height - WindowInsets.statusBars.getTop(this)).toDp() }
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    // One that grows while it comes up would stop where the smaller one ended, its buttons below the screen.
    var tall by remember { mutableIntStateOf(0) }
    LaunchedEffect(tall) { if (tall > 0 && state.targetValue == SheetValue.Expanded) state.show() }
    ModalBottomSheet(
        onDismissRequest = dismiss,
        sheetState = state,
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
                .heightIn(max = most)
                .onSizeChanged { tall = it.height }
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

/** What does something on a page: a word behind the prompt's chevron (docs/design, *Buttons*), pink where it cannot be
 *  undone. Pressed it lies on a ground of 34 in a target of 48; what is not [enabled] is dim. */
@Composable
fun Ask(word: String, bad: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val p = paint
    val touches = remember { MutableInteractionSource() }
    val pressed by touches.collectIsPressedAsState()
    val ink = if (!enabled) p.textDim else if (bad) p.bad else p.text
    Box(
        Modifier.height(48.dp * grown).clickable(touches, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .drawBehind { val h = 34.dp.toPx() * grown(); if (pressed) drawRect(p.rule, Offset(0f, (size.height - h) / 2), Size(size.width, h)) },
        contentAlignment = Alignment.CenterStart,
    ) {
        Row(Modifier.padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(Guide.Text - Guide.Margin - Guide.Bearing).centredOn(Guide.Sign - Guide.Margin)) { GlyphSign("prompt", ink) }
            Words(word, color = ink)
        }
    }
}

/** Acts beside one another, or under where they do not fit, their chevrons beginning on the signs' line. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Acts(modifier: Modifier = Modifier, content: @Composable () -> Unit) =
    FlowRow(modifier.fillMaxWidth().padding(start = Guide.Margin, end = Guide.Right), horizontalArrangement = Arrangement.spacedBy(12.dp)) { content() }

/** What a sheet or a question ends in: its one act as a button (docs/design, *Buttons*), and beside it the way out, where
 *  there is one to [keep] things as they are. [note] is where it will be done or what for, or why it cannot be. */
@Composable
fun Ends(word: String, note: String = "", bad: Boolean = false, works: Boolean = false, enabled: Boolean = true, keep: String? = null, onKeep: () -> Unit = {}, onClick: () -> Unit) =
    BoxWithConstraints(Modifier.fillMaxWidth().padding(start = Guide.Margin, end = Guide.Right, top = 12.dp, bottom = 16.dp)) {
        val act = @Composable { m: Modifier -> Plate(word, note, bad, works, enabled, m, onClick) }
        if (keep == null) act(Modifier.fillMaxWidth())
        else {
            val out = @Composable { m: Modifier -> Plate(keep, "", bad = false, works = false, enabled = true, m, onKeep) }
            // Of one width beside each other, if the longer one has the room; a letter is 0.6 of its size wide.
            val wide = with(LocalDensity.current) { (14.sp * 0.6f * maxOf(keep.length, word.length)).toDp() } + 24.dp
            if (wide <= (maxWidth - 12.dp) / 2) Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) { out(Modifier.weight(1f)); act(Modifier.weight(1f)) }
            else Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { act(Modifier.fillMaxWidth()); out(Modifier.fillMaxWidth()) }
        }
    }

/** The button itself, on a ground of its own and its words in the middle, where nothing that one writes on begins. */
@Composable
private fun Plate(word: String, note: String, bad: Boolean, works: Boolean, enabled: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val p = paint
    val touches = remember { MutableInteractionSource() }
    val pressed by touches.collectIsPressedAsState()
    val ground = when {
        !enabled -> Color.Transparent
        works -> p.surface
        bad -> lerp(p.badWash, p.bad, if (pressed) 0.34f else 0.14f)
        else -> if (pressed) p.ruleStrong else p.rule
    }
    val ink = if (!enabled) p.textDim else if (works) p.textSoft else if (bad) p.bad else p.text
    Row(
        modifier.heightIn(min = 52.dp * grown).clickable(touches, indication = null, enabled = enabled && !works, role = Role.Button, onClick = onClick).drawBehind {
            drawRect(ground)
            val one = 1.dp.toPx()
            if (!enabled) drawRect(p.ruleStrong, Offset(one / 2, one / 2), Size(size.width - one, size.height - one), style = Stroke(one, pathEffect = PathEffect.dashPathEffect(floatArrayOf(4 * one, 4 * one))))
        }.padding(horizontal = 12.dp),
        Arrangement.Center, Alignment.CenterVertically,
    ) {
        if (works) Box(Modifier.padding(end = 10.dp)) { SignMark(Sign.Works) }
        Words(word, color = ink, strong = true)
        if (note.isNotEmpty()) Words(note, Modifier.weight(1f, fill = false).padding(start = 8.dp), color = if (enabled) p.textSoft else p.textDim)
    }
}

/** Asks before what cannot be taken back, in a sheet: what it does, the way out, and it in pink. */
@Composable
fun AsksFirst(what: String, why: String, keep: String, go: String, dismiss: () -> Unit, then: () -> Unit) = Sheet(dismiss) {
    Lines(foot = 15.dp, hang = true) {
        Line(Modifier.step(34.dp), sign = { GlyphSign("close", paint.bad) }) { Words(shownName(what), strong = true, lines = 4) }
        Line(Modifier.step(20.dp)) { Words(shownText(why), color = paint.textSoft, lines = MANY) }
    }
    Ends(go, bad = true, keep = keep, onKeep = dismiss, onClick = then)
}

/** What can be changed, in the one form for it: its icon on the signs' line, its name, its value,
 *  and an arrow. 48 high. */
@Composable
fun Pick(icon: String, name: String, value: String, seal: String? = null, kind: SealKind = SealKind.Machine, onClick: () -> Unit) {
    val p = paint
    Lines(Modifier.press("Change it", onClick = onClick), foot = 15.dp) {
        Line(Modifier.step(25.dp), sign = { GlyphSign(icon) }, end = {
            Row {
                if (seal != null) Seal(seal, 18.dp, Modifier.beside().alignByBaseline(), kind = kind)
                Words(shownName(value), Modifier.padding(start = 8.dp).alignByBaseline())
                Glyph("down", p.textDim, Modifier.padding(start = 12.dp, end = Guide.Bearing).beside().alignByBaseline())
            }
        }) { Words(name, color = p.textDim) }
    }
}

/** A line among those of [Pick] that says what is so, with nothing to choose. */
@Composable
fun Stands(icon: String, name: String, value: String) = Lines(foot = 15.dp) {
    Line(Modifier.step(25.dp), sign = { GlyphSign(icon) }, end = { Words(value, color = paint.textSoft) }) { Words(name, color = paint.textDim) }
}

/** A setting that is on or off, and is switched by a tap: a word, and what it is. [why] only where the word does
 *  not say it. */
@Composable
fun OnOff(name: String, on: Boolean, why: String = "", switch: () -> Unit) {
    val p = paint
    Lines(Modifier.press(if (on) "Switch it off" else "Switch it on", role = Role.Switch, onClick = switch), foot = if (why.isEmpty()) 19.dp else 13.dp) {
        Line(Modifier.step(if (why.isEmpty()) 29.dp else 25.dp), end = { Words(if (on) "on" else "off", color = if (on) p.runBright else p.textDim, strong = on) }) { Words(name) }
        if (why.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(why, color = p.textDim, lines = 4) }
    }
}

/** What is so, and cannot be changed here. */
@Composable
fun Fact(name: String, value: String) = Lines(foot = 11.dp) { Line(Modifier.step(21.dp), end = { Words(value, color = paint.textSoft) }) { Words(name, color = paint.textDim) } }

/** What is told of something: a word, and beside it as many lines as it takes. One with [change] is touched to
 *  change it, or for what [change] does. */
@Composable
fun Told(name: String, value: String, bad: Boolean = false, change: (() -> Unit)? = null) {
    if (value.isBlank()) return
    Row((if (change != null) Modifier.press("Change it", onClick = change) else Modifier).fillMaxWidth().padding(start = Guide.Margin - Guide.Bearing, end = Guide.Right, top = 4.dp, bottom = 4.dp)) {
        Words(name, Modifier.width(96.dp * grown), color = paint.textDim, lines = 2)
        Words(shownName(value), Modifier.weight(1f), color = if (bad) paint.bad else if (change != null) paint.text else paint.textSoft, lines = MANY)
    }
}

/** A part of a sheet that has no pane's name: a hairline and a quiet word. */
@Composable
fun Part(word: String, note: String = "") {
    Hairline(Modifier.padding(top = 12.dp))
    Lines(foot = 7.dp) { Line(Modifier.step(29.dp), end = if (note.isEmpty()) null else ({ Words(note, color = paint.textDim) })) { Words(word, color = paint.textDim) } }
}

/** A line of a form: what it is for, and under it the line itself; [secret] is written unseen, with a word
 *  that shows it. */
@Composable
fun Fill(name: String, value: TextFieldValue, onValue: (TextFieldValue) -> Unit, hint: String, why: String = "", secret: Boolean = false, keys: KeyboardType = KeyboardType.Text) {
    val p = paint
    var seen by remember { mutableStateOf(!secret) }
    Lines(foot = 13.dp, hang = true) {
        Line(Modifier.step(33.dp), end = if (secret) ({ Quiet(if (seen) "hide" else "show") { seen = !seen } }) else null) { Words(name, color = p.textDim) }
        Line(Modifier.step(25.dp), sign = { GlyphSign("prompt", p.text) }) {
            Writing(value, { onValue(it.copy(text = it.text.replace("\n", ""))) }, hint, lines = 3, waits = false, shown = if (seen) VisualTransformation.None else PasswordVisualTransformation(), keys = KeyboardOptions(keyboardType = keys))
        }
        if (why.isNotEmpty()) Line(Modifier.step(24.dp)) { Words(why, color = p.textDim, lines = 6) }
    }
}

/** One of several in a sheet: the chosen one has the crimson leaf. */
@Composable
fun OneOf(name: String, note: String, chosen: Boolean, end: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    val p = paint
    Lines(Modifier.press("Choose it", enabled = !chosen, onClick = onClick), foot = if (note.isEmpty()) 19.dp else 13.dp, hang = true) {
        Line(Modifier.step(if (note.isEmpty()) 29.dp else 23.dp), sign = if (chosen) ({ SignMark(Sign.Here) }) else null, end = end) {
            Words(shownName(name), color = if (chosen) p.text else p.textSoft, strong = chosen)
        }
        if (note.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(shownText(note), color = p.textDim, lines = 3) }
    }
}
