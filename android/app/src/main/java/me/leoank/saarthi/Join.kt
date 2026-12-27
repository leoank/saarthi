package me.leoank.saarthi

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.JoinException
import uniffi.saarthi_core.JoinKind
import uniffi.saarthi_core.hubName
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.shownText

/** An invite (docs/design, *Joining a hub*): which hub, as whom and under what name, and nothing is done before the person says so. */
@Composable
fun JoinSheet(conn: Connection, joining: Joining) = Sheet(conn::leaveJoining) {
    val p = paint
    val leave = conn::leaveJoining
    var name by remember(joining) { mutableStateOf(Joining.phoneName().let { TextFieldValue(it, TextRange(it.length)) }) }
    Column(Modifier.imePadding().verticalScroll(rememberScrollState())) {
        Headline(Pane.Hubs, Modifier.padding(top = 34.dp, bottom = 12.dp), english = "join a hub")
        when (val step = joining.step) {
            is Joining.Step.Looks -> {
                Which("", joining.at)
                Says(if (step.tailnet) "The link has a key of the hub's tailnet. This phone joins that first, as a device of its own. It may take a minute." else "Asking the hub what this link is.")
                Busy(if (step.tailnet) "joining the tailnet" else "asking", System.currentTimeMillis())
            }
            Joining.Step.Far -> {
                Which("", joining.at)
                Says("This phone does not reach it from where it is. The link brings a key of another network, a tailnet. With it this phone joins that network as a device, and whoever runs it sees the phone there.")
                Says("Go on only if you know who made this link. Not now joins nothing, and leaves the link as it is.", dim = true)
                Ends("go on", keep = "not now", onKeep = leave, felt = false, onClick = joining::goOn)
            }
            is Joining.Step.Asks -> {
                val info = step.info
                Which(info.hub, joining.at)
                Told("as", info.person)
                if (info.name.isNotEmpty()) Told("called", info.name)
                else Fill("called", name, { name = it }, "a name for this phone", step.no.orEmpty())
                step.no?.takeIf { info.name.isNotEmpty() }?.let { Says(it, bad = true) }
                Says("It may do what ${shownName(info.person)} may, and gets a way in of its own, which can be revoked on the hub's page.")
                val known = conn.hubs.firstOrNull { it.address.trim().trimEnd('/') == joining.link.hub.trimEnd('/') }
                val now = conn.hubs.firstOrNull { it.id == conn.activeId }
                if (known != null) Says("This phone knows this hub already, as ${known.title}. That way in stays, beside this one.")
                else if (now != null) Says("The app goes to this hub then. ${now.title} stays in the settings.")
                Says(if (step.again) "This phone asked before, and no answer came. It asks for the same again, and joins once." else "The link is good for ${left(info.expiresMs)}. Not now leaves it as it is.", dim = true)
                val said = if (info.name.isNotEmpty()) info.name else hubName(name.text)
                Ends("join", enabled = said.isNotEmpty(), keep = "not now", onKeep = leave) { joining.join(said) }
            }
            is Joining.Step.Joins -> {
                Which(step.info.hub, joining.at)
                Says("The hub has not answered yet. This phone asks again by itself, and joins once, however often it asks.")
                Busy("joining", step.sinceMs)
            }
            is Joining.Step.Failed -> when (step.why) {
                is JoinException.Over -> No("This invite was used, or is over.", "Ask whoever sent it for another. The hub does not say which of the two it was.") { Ends("close", felt = false, onClick = leave) }
                is JoinException.TooMany -> No("Too many links that are not good came from here.", "The hub takes no more for a minute. If yours is good, it still is.") { Ends("try again", keep = "close", onKeep = leave, onClick = joining::look) }
                is JoinException.Away -> No("${joining.at} is not reached.", (if (joining.open) "This phone asked to join before, and no answer came: it may be in. Try again when the hub is reached." else "Nothing is spent: the link is good until it runs out.") + (if (joining.link.tailnetKey == null) " Is this phone on a network that has the hub?" else " The tailnet of the link did not bring this phone there either.")) { Ends("try again", keep = "not now", onKeep = leave, onClick = joining::look) }
                is JoinException.NoAnswer -> No("The hub did not answer.", "It may have let this phone in. Try again: it asks for the same, and joins once.") { Ends("try again", keep = "not now", onKeep = leave, onClick = joining::look) }
                else -> No("The hub does not take it.", step.why.message.orEmpty().replaceFirstChar { it.uppercase() } + ".") { Ends("close", felt = false, onClick = leave) }
            }
            Joining.Step.NotForPhones -> {
                val clipboard = LocalClipboardManager.current
                val machine = joining.link.kind == JoinKind.MACHINE
                Lines(foot = 4.dp) { Line(Modifier.step(24.dp), sign = { GlyphSign("machine") }) { Words(if (machine) "This link is for a machine." else "This link is for an app.", strong = true, lines = 2) } }
                Says(if (machine) "It invites one that runs sessions. On that machine: saarthi join, and paste the link. It is still good." else "It invites one that works with saarthi, as a notebook does. Give the link to that app. It is still good.", hang = true)
                Ends("copy the link", keep = "close", onKeep = leave, felt = false) { clipboard.setText(AnnotatedString(joining.text)); leave() }
            }
        }
    }
}

@Composable
private fun Which(name: String, at: String) = Lines(foot = 12.dp) {
    if (name.isNotEmpty()) Line(Modifier.step(24.dp)) { Words(AnnotatedString(shownName(name)), style = Type.Title, lines = 3) }
    Line(Modifier.step(22.dp)) { Words(shownName(at), color = if (name.isEmpty()) paint.text else paint.textSoft, lines = 2) }
}

@Composable
private fun Says(text: String, dim: Boolean = false, bad: Boolean = false, hang: Boolean = false) =
    Lines(foot = 4.dp, hang = hang) { Line(Modifier.step(20.dp)) { Words(shownText(text), color = if (bad) paint.bad else if (dim) paint.textDim else paint.textSoft, lines = 8) } }

@Composable
private fun No(what: String, why: String, ends: @Composable () -> Unit) {
    Lines(foot = 4.dp) { Line(Modifier.step(24.dp), sign = { SignMark(Sign.Failed) }) { Words(shownName(what), strong = true, lines = 3) } }
    Says(why, hang = true)
    ends()
}

/** The button while the hub is asked, with how long it has been. */
@Composable
private fun Busy(word: String, sinceMs: Long) {
    var now by remember(word) { mutableStateOf(sinceMs) }
    LaunchedEffect(word) { while (true) { delay(1000); now = System.currentTimeMillis() } }
    Ends(word, ((now - sinceMs) / 1000).let { if (it < 2) "" else "$it s" }, works = true) {}
}

private fun left(untilMs: Long): String {
    val s = ((untilMs - System.currentTimeMillis()) / 1000).coerceAtLeast(0)
    fun many(n: Long, what: String) = "$n more $what" + if (n == 1L) "" else "s"
    return if (s < 90) many(s, "second") else if (s < 5400) many((s + 30) / 60, "minute") else many((s + 1800) / 3600, "hour")
}
