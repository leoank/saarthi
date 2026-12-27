package me.leoank.saarthi

import android.os.SystemClock
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.saarthi_core.AskedKind
import uniffi.saarthi_core.FolderInfo
import uniffi.saarthi_core.FolderLine
import uniffi.saarthi_core.FolderLineKind
import uniffi.saarthi_core.FolderProgram
import uniffi.saarthi_core.FolderTrust
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.folderCanBeTrusted
import uniffi.saarthi_core.folderGives
import uniffi.saarthi_core.folderLines
import uniffi.saarthi_core.folderSays
import uniffi.saarthi_core.folderWord
import uniffi.saarthi_core.programEnds
import uniffi.saarthi_core.programLines
import uniffi.saarthi_core.shortPath
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.unfollowedSays

/** A directory on a machine, of which its settings are asked for one agent (ADR-0114). */
data class FolderAt(val nodeId: String, val cwd: String, val harness: String)

/** What a folder would have a session run, as the machine said when it was last asked; or [why] it did not. */
class Looked(val folder: FolderInfo?, val why: String = "", /** It says something else than what was to be trusted. */ val moved: Boolean = false)

/** The folder of a session or of one to be started (docs/design, *A folder that nobody trusted*): what trust gives away, all that it would run,
 *  and at the foot to leave it out, at any time, or to trust it, once its end was in view. [sandbox]: the profile that it was opened under, where
 *  that is one. */
@Composable
internal fun TrustSheet(model: AgentsModel, at: FolderAt, sandbox: String, dismiss: () -> Unit) = Sheet(dismiss) {
    val machine = model.conn.node(at.nodeId)
    val name = machine?.name?.let(::shownName) ?: "a gone machine"
    val looked = model.looked[at]
    LaunchedEffect(at) { model.lookAt(at) }
    val f = looked?.folder
    val shown = f != null && folderSays(f).isNotEmpty() && machine?.connected == true && machine.mayTrust
    Column(if (shown) Modifier.fillMaxHeight(0.92f) else Modifier) {
        Lines(foot = 11.dp, hang = true) {
            Line(Modifier.step(34.dp), sign = { GlyphSign("folder", paint.text) }, end = { Seal(name, 24.dp) }) { Words(shownName(shortPath(f?.folder?.ifEmpty { null } ?: at.cwd)), strong = true, lines = 3) }
            Line(Modifier.step(20.dp)) { Words("on $name", color = paint.textDim) }
        }
        when {
            machine?.connected != true -> Said("$name is away, so what the folder has cannot be seen now.")
            // Whoever looks here may not trust there: it is said, and nothing is offered.
            !machine.mayTrust -> Said("Its own settings are left out. Only somebody whose machine $name is, or an admin, can see and trust them.")
            looked == null -> Said("one moment")
            f == null -> Said(looked.why)
            folderSays(f).isEmpty() -> Said("It brings no settings of its own.")
            else -> Folder(model, at, f, looked.moved, name, sandbox, Modifier.weight(1f), dismiss)
        }
    }
}

@Composable
private fun Said(words: String) = Lines(foot = 26.dp, hang = true) { Line(Modifier.step(26.dp)) { Words(words, color = paint.textSoft, lines = MANY) } }

@Composable
private fun Folder(model: AgentsModel, at: FolderAt, f: FolderInfo, moved: Boolean, machine: String, sandbox: String, modifier: Modifier, dismiss: () -> Unit) {
    val given = f.trust == FolderTrust.GIVEN
    val changed = f.trust == FolderTrust.CHANGED
    val can = remember(f) { folderCanBeTrusted(f) }
    // Of another reading nothing was seen yet.
    var all by remember(f.seen) { mutableStateOf(false) }
    var seen by remember(f.seen) { mutableStateOf(false) }
    val since = remember(f.seen, seen) { SystemClock.uptimeMillis() }
    var reading by remember(f.seen) { mutableStateOf<FolderProgram?>(null) }
    var asks by remember { mutableStateOf(false) }
    val lines = remember(f, all) { folderLines(f, all) }
    val list = rememberLazyListState()
    LaunchedEffect(f.seen) { list.scrollToItem(0) }
    val scope = rememberCoroutineScope()
    val end by remember(list) { derivedStateOf { list.end() } }
    val strong = Type.Strong
    val gives = remember(f, machine, sandbox) { folderGives(f, machine, sandbox, System.currentTimeMillis(), offsetSeconds(), model.conn.you) }
    LazyColumn(modifier.place(list), list) {
        item {
            Headline(Pane.Trust, Modifier.padding(top = 24.dp), english = if (!can) "cannot be trusted" else if (given) "trusted" else if (changed) "changed since" else Pane.Trust.english, asks = changed)
            Lines(foot = 14.dp) {
                if (moved) Line(Modifier.step(31.dp)) { Words("It changed while you looked. This is how it is now: look once more.", color = paint.attention, strong = true, lines = MANY) }
                Line(Modifier.step(if (moved) 24.dp else 31.dp)) {
                    Words(buildAnnotatedString { for (g in gives) if (g.strong) withStyle(SpanStyle(color = paint.text, fontWeight = strong.fontWeight)) { append(g.text) } else append(g.text) }, color = paint.textSoft, lines = MANY)
                }
            }
        }
        itemsIndexed(lines) { i, l -> FolderRow(l, lines.untold(i), lines.getOrNull(i + 1), { all = true }) { reading = f.programs.firstOrNull { it.path == l.path } } }
        item { Box(Modifier.fillMaxWidth().onGloballyPositioned { if (it.boundsInWindow().height >= it.size.height - 1) seen = true }.padding(bottom = 13.dp)) }
    }
    if (end || seen) Hairline() else {
        val rest by remember(list, lines) { derivedStateOf { lines.drop(list.seen().coerceAtLeast(0)).count { it.kind == FolderLineKind.WHAT || it.kind == FolderLineKind.PROGRAM } } }
        Hairline(color = paint.attentionRule)
        Lines(Modifier.press("Go on to the rest") { scope.launch { list.animateScrollBy(list.layoutInfo.viewportSize.height * 0.9f, tween(260)) } }, foot = 7.dp, hang = true) {
            Line(Modifier.step(25.dp), sign = { GlyphSign("down", paint.attention) }, end = { if (!enlarged) Words("go on", color = paint.attention) }) {
                Words(if (rest > 0) "$rest more to see" else "a little more", color = paint.attention, strong = true)
            }
        }
    }
    if (given) Answer(1, "trust it no more", "", note = "asks first") { asks = true }
    else {
        Answer(1, "leave it out", "", onClick = dismiss)
        if (can) Answer(2, "trust it", "", note = if (!seen) (if (enlarged) "once seen" else "once the rest was seen") else if (enlarged) "" else "from the next start", enabled = seen) {
            // What is in view for the first time when its end comes takes no touch for a moment.
            if (SystemClock.uptimeMillis() - since >= Settling.WAIT) model.trust(at, f) { dismiss() }
        }
    }
    reading?.let { p -> Sheet({ reading = null }) { Program(p) } }
    if (asks) AsksFirst(
        "trust ${folderWord(f.folder)} no more?", "Its own settings are left out from the next start. What runs goes on as it began.",
        keep = "keep it", go = "trust it no more", dismiss = { asks = false },
    ) { asks = false; model.trust(at, null) { dismiss() } }
}

/** Whether nothing over the program at [i] says where it lies: two may have one name. */
private fun List<FolderLine>.untold(i: Int): Boolean =
    subList(0, i).lastOrNull { it.kind != FolderLineKind.PROGRAM }.let { it?.kind == FolderLineKind.FILE && it.text != this[i].text }

/** One line of what a folder would run; of a program all of its path when it is [untold]. */
@Composable
private fun FolderRow(l: FolderLine, untold: Boolean, next: FolderLine?, more: () -> Unit, read: () -> Unit) {
    val p = paint
    when (l.kind) {
        FolderLineKind.FILE -> Lines(Modifier.padding(top = 8.dp), foot = 3.dp) {
            Line(Modifier.step(17.dp), end = if (l.changed) ({ Words("changed", color = p.attention, strong = true) }) else null) { Words(l.text, color = p.textDim, lines = 3) }
        }
        FolderLineKind.HEAD -> Lines(foot = 7.dp) {
            Line(Modifier.step(21.dp)) { Words(buildAnnotatedString { withStyle(SpanStyle(color = p.text, fontWeight = Type.Strong.fontWeight)) { append(l.text) }; if (l.note.isNotEmpty()) append("  " + l.note) }, color = p.textSoft, lines = 3) }
        }
        FolderLineKind.WHAT -> Lines(Modifier.padding(bottom = if (next?.kind == FolderLineKind.WHAT) 6.dp else 8.dp).wash(p.surface), foot = 9.dp) { Line(Modifier.step(19.dp)) { Words(l.text, lines = MANY) } }
        FolderLineKind.SAYS -> Lines(foot = 11.dp) { Line(Modifier.step(15.dp)) { Words(l.text, color = p.textSoft, lines = MANY) } }
        FolderLineKind.PROGRAM -> Lines(if (l.path.isEmpty()) Modifier else Modifier.press("Read it", onClick = read), foot = 15.dp, hang = true) {
            Line(Modifier.step(23.dp), sign = { GlyphSign("read", if (l.changed) p.attention else p.textSoft) }, end = { if (!enlarged) Words(if (l.changed) "changed, ${l.note}" else l.note, color = if (l.changed) p.attention else p.textDim) }) {
                Words((if (l.path.isEmpty()) "" else "read ") + if (untold) l.text else l.text.substringAfterLast('/'), color = if (l.changed) p.attention else p.text, lines = if (untold) MANY else 2)
            }
        }
        FolderLineKind.REST -> Lines(Modifier.press("Show them", onClick = more), foot = 17.dp, hang = true) {
            Line(Modifier.step(29.dp), sign = { GlyphSign("next", p.textDim) }, end = { Words(l.note, color = p.textDim) }) { Words(l.text, color = p.textSoft, lines = 2) }
        }
        FolderLineKind.LACKS -> Lines(Modifier.padding(top = 8.dp), foot = 5.dp) { Line(Modifier.step(17.dp)) { Words(l.text, color = p.textDim, lines = MANY) } }
    }
}

/** What a program of the folder's says: a stranger's text, numbered, with nothing in it that does not show. */
@Composable
private fun Program(of: FolderProgram) {
    val lines = remember(of) { programLines(of) }
    val digits = remember(lines) { lines.maxOf { it.number.toInt() }.toString().length }
    Column(Modifier.fillMaxHeight(0.92f)) {
        Lines(foot = 11.dp, hang = true) { Line(Modifier.step(34.dp), sign = { GlyphSign("read", paint.text) }) { Words(shownName(of.path), strong = true, lines = 3) } }
        val list = rememberLazyListState()
        LazyColumn(Modifier.weight(1f).place(list), list) { 
            itemsIndexed(lines) { i, l -> AskedLineOf(l, lines.getOrNull(i - 1), lines, digits) }
            item { Lines(foot = 26.dp) { Line(Modifier.step(26.dp)) { Words(programEnds(of), color = paint.textDim, lines = 3) } } }
        }
    }
}

/** On a session that goes without its folder's settings, a line of its head; once they are trusted from here, that, and to begin it anew. */
@Composable
internal fun UnfollowedLines(model: AgentsModel, s: SessionInfo, look: () -> Unit, anew: (() -> Unit)?) {
    val u = s.unfollowed ?: return
    val trusted = model.isTrusted(s)
    val color = if (u.changed && !trusted) paint.attention else paint.textSoft
    Line(Modifier.step(24.dp).press("What the folder would run", onClick = look), sign = { GlyphSign("folder", color) }, end = { Glyph("next", paint.textDim, Modifier.padding(end = Guide.Bearing).beside()) }) {
        Words(if (trusted) "${folderWord(u.folder)} is trusted from the next start" else unfollowedSays(u), color = color, lines = 2)
    }
    if (trusted && anew != null) Line(Modifier.step(24.dp).press("End it and go on with it", onClick = anew), sign = { GlyphSign("enter", paint.text) }, end = { if (!enlarged) Words("asks first", color = paint.textDim) }) { Words("start this one anew now", strong = true) }
}

/** Under the folder of a session that is to be started: how it stands with its settings; nothing where it brings none. */
@Composable
internal fun FolderStands(model: AgentsModel, at: FolderAt, look: () -> Unit) {
    val f = model.looked[at]?.folder ?: return
    val says = folderSays(f)
    if (says.isEmpty()) return
    val color = if (f.trust == FolderTrust.CHANGED) paint.attention else paint.textSoft
    Lines(Modifier.press("What the folder would run", onClick = look), foot = 19.dp, hang = true) {
        Line(Modifier.step(29.dp), end = { Glyph("next", paint.textDim, Modifier.padding(end = Guide.Bearing).beside()) }) { Words(says, color = color, lines = 2) }
    }
}
