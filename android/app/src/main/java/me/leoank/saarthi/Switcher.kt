package me.leoank.saarthi

import android.os.SystemClock
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.ago
import uniffi.saarthi_core.sessionWorking

/** Something open in a workspace (ADR-0076): a session, a notebook page, a shell, a
 *  machine's health or what a session changed, as the switcher lists it. */
data class Place(val w: Workspace, val screen: Screen)

/** Whether a screen is something open, for the switcher, rather than a workspace's root or
 *  one of its lists. */
fun Screen.isPlace(): Boolean =
    this is Screen.Session || this is Screen.Notebook || this is Screen.Terminal || this is Screen.Health || this is Screen.Changes

/** How the switcher names a place: its title and a line on where and what it is, behind a sign or its machine's
 *  seal; null once it is gone (a shell closed, a session neither live nor open on this phone). */
class PlaceLabel(val title: String, val meta: String, val hot: Boolean = false, val sign: @Composable () -> Unit)

fun HubModel.label(p: Place): PlaceLabel? {
    fun where(nodeId: String): String = conn.node(nodeId)?.name ?: "a gone machine"
    return when (val s = p.screen) {
        is Screen.Session -> {
            val info = conn.session(s.nodeId, s.sessionId) ?: agents.opened(s.nodeId, s.sessionId)?.session ?: return null
            val asks = agents.pendingFor(info).isNotEmpty()
            val works = info.endedMs == null && sessionWorking(info)
            PlaceLabel(info.title(), "${where(s.nodeId)}, " + if (asks) "needs you" else if (info.endedMs != null) "ended" else if (works) "working" else "ready", asks) { SignMark(if (asks) Sign.NeedsYou else if (works) Sign.Works else Sign.Ready) }
        }
        is Screen.Notebook -> PlaceLabel(s.namespace, "a notebook on ${where(s.nodeId)}") { GlyphSign("read") }
        is Screen.Terminal -> {
            val sh = machines.shell(s.shellId) ?: return null
            val title = machines.held[sh.nodeId].orEmpty().firstOrNull { it.id == sh.shellId }?.title.orEmpty()
            PlaceLabel(title.ifEmpty { "a shell" }, sh.ended ?: "on ${sh.nodeName}, opened ${ago(sh.startedMs, System.currentTimeMillis())}") { GlyphSign("shell") }
        }
        is Screen.Health -> PlaceLabel(where(s.nodeId), "a machine") { Seal(where(s.nodeId), 18.dp) }
        is Screen.Changes -> {
            val info = conn.session(s.nodeId, s.sessionId) ?: agents.opened(s.nodeId, s.sessionId)?.session
            PlaceLabel("what it changed", info?.title() ?: "a session") { GlyphSign("edit") }
        }
        else -> null
    }
}

/** Everything open across the workspaces, most recent first (ADR-0076): a tap goes there, a long press opens
 *  it in the other pane when the screen is split, the cross drops it (and leaves a shell). */
@Composable
fun SwitcherSheet(
    model: HubModel,
    places: List<Place>,
    current: Place?,
    go: (Place) -> Unit,
    /** Opens it in the other pane, when the screen is split. */
    goOther: ((Place) -> Unit)? = null,
    close: (Place) -> Unit,
    dismiss: () -> Unit,
) = Sheet(dismiss) {
    val p = paint
    val shown = places.mapNotNull { x -> model.label(x)?.let { x to it } }
    Lines(foot = 13.dp) {
        Line(Modifier.step(34.dp), end = { Words("${shown.size}", color = p.textDim) }) { Words("what is open", strong = true) }
        Line(Modifier.step(20.dp)) { Words(if (shown.isEmpty()) "Nothing yet. Sessions, notebooks and shells you open gather here." else "swipe along the tabs to step", color = p.textDim, lines = 3) }
    }
    LazyColumn(Modifier.weight(1f, fill = false), contentPadding = PaddingValues(bottom = 16.dp)) {
        items(shown, key = { it.first.toString() }) { (place, l) ->
            Box(if (place == current) Modifier.wash(p.surface) else Modifier) {
                Lines(Modifier.press("Go there", onHold = goOther?.let { o -> { o(place) } }) { go(place) }, foot = 13.dp, hang = true) {
                    ButtonLine(Modifier.step(23.dp), sign = l.sign, buttons = { GlyphButton("close", "Close ${l.title}", p.textDim) { close(place) } }) { Words(l.title, strong = place == current) }
                    Line(Modifier.step(20.dp)) { Words(l.meta, color = if (l.hot) p.attention else p.textDim) }
                }
            }
        }
    }
}

/** What waits on the owner, answered here from whatever workspace is in front (ADR-0076):
 *  each request with the session it is from and a way to open it. */
@Composable
fun NeedsYouSheet(model: HubModel, open: (nodeId: String, sessionId: String) -> Unit, dismiss: () -> Unit) {
    val conn = model.conn
    val settling = remember { Settling(SystemClock::uptimeMillis) }
    settling.show(conn.pending.map { it.id })
    Sheet(dismiss) {
        Headline(Pane.NeedsYou, Modifier.padding(top = 34.dp, bottom = 10.dp), note = "${conn.pending.size}")
        LazyColumn(Modifier.heightIn(max = 600.dp)) {
            itemsIndexed(conn.pending.sortedBy { it.createdMs }, key = { _, p -> p.id }) { i, p ->
                val s = conn.session(p.nodeId, p.sessionId)
                val machine = conn.node(p.nodeId)?.name.orEmpty()
                Act(s?.title() ?: "a session", listOfNotNull(machine, shortAge(p.createdMs)).joinToString(", "), leads = s != null, enabled = s != null) { open(p.nodeId, p.sessionId) }
                PendingCard(model.agents, p, null, settling, Modifier.padding(bottom = 12.dp), headline = false, niche = i == 0)
            }
        }
    }
}
