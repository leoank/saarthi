package me.leoank.saarthi

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.coreVersion

/** The four themes (ADR-0102), by what sets each apart. */
private val THEMES = mapOf(
    "dusk" to "साँझ: a black without colour, teal in the shade",
    "soot" to "काजल: a slightly warmer black, no red",
    "lac" to "लाख: red in the shade and the leaves",
    "day" to "दिन: paper and dark teal ink",
)

/** The app's settings in four parts (docs/design, *Settings*; ADR-0076): *general*, the hubs it knows,
 *  how it looks and its notifications, and one for each workspace. A setting is a word and what it is.
 *  Folded the parts are words over them; with room ([wide]) a list at the left. It opens on [start]'s. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsScreen(
    model: HubModel,
    snackbar: SnackbarHostState,
    back: (() -> Unit)?,
    tryDemo: () -> Unit = {},
    start: Workspace? = null,
    openAccounts: () -> Unit = {},
    /** Usage and time by project, account, model or machine (ADR-0088). */
    openStats: () -> Unit = {},
    wide: Boolean = false,
    /** What was gone to by its name, to be opened at once, and what is told when it is. */
    goal: String? = null,
    reached: () -> Unit = {},
) {
    // Null for *general*.
    var part by remember(start, goal) { mutableStateOf(start) }
    val parts = listOf<Workspace?>(null) + (Workspace.entries - Workspace.More)
    val head = @Composable {
        if (back != null) PageHead("settings", back = back) else Lines(foot = 16.dp) { Line(Modifier.step(34.dp)) { Words("settings", strong = true) } }
    }
    val body = @Composable {
        when (part) {
            null -> General(model, tryDemo, goal, reached)
            Workspace.Agents -> Agents(model, openAccounts, openStats)
            Workspace.Machines -> Machines(model, goal, reached)
            else -> Lines { Line(Modifier.step(31.dp)) { Words("Nothing to set yet. Which notebook a new project begins in, and how, will stand here; a notebook keeps its own settings itself.", color = paint.textDim, lines = 6) } }
        }
        Spacer(Modifier.height(24.dp))
    }
    Box(Modifier.fillMaxSize()) {
        if (wide) Row(Modifier.fillMaxSize()) {
            Column(Modifier.weight(1f)) {
                head()
                for (t in parts) OneOf(t?.label ?: "general", "", t == part) { part = t }
            }
            Box(Modifier.width(1.dp).fillMaxHeight().background(paint.rule))
            Box(Modifier.weight(1f)) { Half { Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(top = 8.dp)) { body() } } }
        } else Column(Modifier.fillMaxSize()) {
            head()
            val each = @Composable { for (t in parts) Quiet(t?.label ?: "general", null, Modifier.padding(vertical = 14.dp), on = t == part) { part = t } }
            val room = Modifier.fillMaxWidth().padding(horizontal = Guide.Margin - Guide.Bearing)
            // With large letters they are wider than a line, and would touch.
            if (enlarged) FlowRow(room, horizontalArrangement = Arrangement.spacedBy(20.dp)) { each() } else Row(room, horizontalArrangement = Arrangement.SpaceBetween) { each() }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) { body() }
        }
        Notices(snackbar, Modifier.align(Alignment.BottomCenter))
    }
    // A hub from a pairing link is shown in full, and added only when it is saved.
    model.conn.pairing?.let { paired ->
        HubSheet(paired, model.conn.hubs.isEmpty(), isNew = true, dismiss = { model.conn.pairing = null }, save = { model.conn.saveHub(it); model.conn.pairing = null })
    }
}

@Composable
private fun Section(pane: Pane, note: String = "") = Headline(pane, Modifier.padding(top = 25.dp, bottom = 10.dp), note = note)

@Composable
private fun General(model: HubModel, tryDemo: () -> Unit, goal: String?, reached: () -> Unit) {
    val conn = model.conn
    val p = paint
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    var editing by remember { mutableStateOf<HubProfile?>(null) }
    // A first start shows its three ways in (add, pair, demo) rather than the form.
    var adding by remember { mutableStateOf(false) }
    var theme by remember { mutableStateOf(false) }
    LaunchedEffect(goal) {
        when {
            goal == "theme" -> theme = true
            goal == "add" -> adding = true
            goal?.startsWith("hub ") == true -> editing = conn.hubs.firstOrNull { it.id == goal.removePrefix("hub ") }
            else -> return@LaunchedEffect
        }
        reached()
    }
    Section(Pane.Hubs, if (conn.hubs.isEmpty()) "" else "${conn.hubs.size}")
    for (h in conn.hubs) HubLines(model, h) { editing = h }
    if (conn.hubs.isEmpty()) Lines(foot = 11.dp) {
        // An invite's code is read by the phone's camera, as is one of `saarthi ctl pair`.
        Line(Modifier.step(29.dp)) { Words("None yet. The hub's page, or saarthi invite client on a machine that is in, shows a code for this phone's camera, or a link to copy.", color = p.textSoft, lines = 5) }
    }
    Acts(Modifier.padding(top = 4.dp)) {
        Ask("add a hub") { adding = true }
        Ask("paste its link") {
            clipboard.getText()?.text.orEmpty().let { if (!conn.joinFrom(it) && !conn.pairFrom(it)) conn.say("No invite is copied. The hub's page makes one, and saarthi invite client") }
        }
        if (conn.hubs.isEmpty()) Ask("look at the demo", onClick = tryDemo)
    }
    Section(Pane.Look)
    Pick("awake", "theme", Look.palette.name) { theme = true }
    OnOff("Hindi beside the English", Look.hindi) { Look.showHindi(conn.prefs, !Look.hindi) }
    Section(Pane.Notices)
    var link by remember { mutableStateOf(LinkService.enabled(context)) }
    // Looked at again each time this is shown: the answer comes from a system screen.
    var unrestricted by remember { mutableStateOf(LinkService.unrestricted(context)) }
    androidx.lifecycle.compose.LifecycleResumeEffect(Unit) {
        unrestricted = LinkService.unrestricted(context)
        onPauseOrDispose { }
    }
    OnOff("hold a link to the hub", link, if (link) "They come straight from the hub, and a silent one shows that the link is held." else "They come over UnifiedPush, through a push server.") { link = !link; LinkService.setEnabled(context, link) }
    if (link && !unrestricted) Lines(Modifier.press("Ask Android for it") {
        context.startActivity(android.content.Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).setData(android.net.Uri.parse("package:${context.packageName}")))
    }, foot = 13.dp) {
        Line(Modifier.step(25.dp), end = { Glyph("next", p.attention, Modifier.padding(end = Guide.Bearing).beside()) }) { Words("let it run in the background", color = p.attention) }
        Line(Modifier.step(20.dp)) { Words("Android cuts the link while the phone sleeps.", color = p.textDim, lines = 2) }
    }
    Section(Pane.About)
    Row(Modifier.fillMaxWidth().padding(start = Guide.Margin, top = 10.dp, bottom = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Wheel(48.dp)
        Wordmark(Modifier.padding(start = 14.dp))
    }
    val pkg = remember { context.packageManager.getPackageInfo(context.packageName, 0) }
    Fact("app", pkg.versionName.orEmpty())
    Fact("core", remember { runCatching { coreVersion() }.getOrDefault("not loaded") })
    Fact("phone", "${Build.MODEL}, Android ${Build.VERSION.RELEASE}")
    if (theme) ChoiceSheet(Pane.Look, "theme", Palettes.All.map { Triple(it.name, it.name, THEMES[it.name].orEmpty()) }, Look.palette.name, { theme = false }) { name -> Look.choose(conn.prefs, Palettes.All.first { it.name == name }) }
    if (adding || editing != null) {
        val h = editing
        val done = { adding = false; editing = null }
        HubSheet(
            h, conn.hubs.isEmpty(), whom = h?.let(conn.hubs::asWhom).orEmpty(), isNew = h == null, dismiss = done, save = { conn.saveHub(it); done() },
            delete = h?.let { { conn.removeHub(it.id); done() } }, forget = h?.takeIf { it.viaTailnet }?.let { { conn.forgetTailnet(it.id); done() } },
        )
    }
}

/** A hub the phone knows: a tap connects to it, and the one it is connected to has the leaf. */
@Composable
private fun HubLines(model: HubModel, h: HubProfile, edit: () -> Unit) {
    val conn = model.conn
    val p = paint
    val here = h.id == conn.activeId
    val (state, ink) = when {
        !here -> "" to p.textDim
        conn.link == Link.Connected -> "connected" to p.runBright
        conn.link == Link.Connecting -> "connecting" to p.textSoft
        conn.link == Link.Reconnecting -> "reconnecting" to p.textSoft
        else -> "not connected" to p.bad
    }
    Lines(Modifier.press(if (here) "Change it" else "Connect to it") { if (here) edit() else conn.activate(h.id) }, foot = 11.dp, hang = true) {
        ButtonLine(Modifier.step(25.dp), sign = { if (here) SignMark(Sign.Here) }, buttons = { GlyphButton("next", "Change ${h.title}", p.textDim, before = 24.dp, onClick = edit) }) { Words(h.title, color = if (here) p.text else p.textSoft, strong = here) }
        Line(Modifier.step(20.dp), end = { Words(state, color = ink) }) {
            val whom = conn.hubs.asWhom(h)
            Words((if (whom.isEmpty()) "" else "as $whom, ") + h.address.trim().removePrefix("http://"), color = p.textDim)
        }
        val why = conn.connectError
        if (here && conn.link == Link.Disconnected && !why.isNullOrBlank()) Line(Modifier.step(20.dp)) { Words(why, color = p.textDim, lines = 4) }
    }
}

@Composable
private fun Agents(model: HubModel, openAccounts: () -> Unit, openStats: () -> Unit) {
    val agents = model.agents
    Section(Pane.Accounts)
    // The Claude accounts the hub holds (ADR-0039).
    if (model.conn.claudeTokens.isNotEmpty()) Act("Claude", model.conn.claudeTokens.joinToString(", ") { it.name }, icon = "account", leads = true, onClick = openAccounts)
    Act("usage", "by project", icon = "project", leads = true, onClick = openStats)
    Section(Pane.Sessions)
    OnOff("wrap long lines", agents.wrap, "Code, changes and output; off, they scroll sideways.") { agents.toggleWrap() }
    OnOff("show every step", agents.openTurns, "Off, those between two things Claude said are one line.") { agents.toggleOpenTurns() }
}

@Composable
private fun Machines(model: HubModel, goal: String?, reached: () -> Unit) {
    var keys by remember { mutableStateOf(false) }
    LaunchedEffect(goal) { if (goal == "keys") { keys = true; reached() } }
    Section(Pane.Shells)
    Act("keys over the keyboard", "${KeyBar.keys(model.machines.keyBar).size}", leads = true, hang = false) { keys = true }
    if (keys) KeyBarEditor(model.machines.keyBar, model.machines::changeKeyBar) { keys = false }
}

/** Adds a hub or changes one: its address, client token and name, and the key with which the phone joins
 *  its tailnet. */
@Composable
private fun HubSheet(initial: HubProfile?, first: Boolean, whom: String = "", isNew: Boolean, dismiss: () -> Unit, save: (HubProfile) -> Unit, delete: (() -> Unit)? = null, forget: (() -> Unit)? = null) {
    val at = { s: String? -> TextFieldValue(s.orEmpty(), TextRange(s.orEmpty().length)) }
    var name by remember { mutableStateOf(at(initial?.name)) }
    var address by remember { mutableStateOf(at(initial?.address)) }
    var token by remember { mutableStateOf(at(initial?.token)) }
    var key by remember { mutableStateOf(at(initial?.tailnetKey)) }
    var host by remember { mutableStateOf(at(initial?.tailnetHost)) }
    var deleting by remember { mutableStateOf(false) }
    var forgetting by remember { mutableStateOf(false) }
    val called = initial?.title.orEmpty() + if (whom.isEmpty()) "" else ", as $whom"
    val id = remember { initial?.id ?: java.util.UUID.randomUUID().toString() }
    val draft = HubProfile(
        id = id, name = name.text.trim(), address = address.text.trim(), token = token.text.trim(),
        tailnetKey = key.text.trim(), tailnetHost = host.text.trim(), tailnetEpoch = initial?.tailnetEpoch ?: 0, person = initial?.person.orEmpty(),
    )
    Sheet(dismiss) {
        Column(Modifier.imePadding()) {
            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
                Headline(Pane.Hubs, Modifier.padding(top = 34.dp), english = if (isNew) "add a hub" else "change $called")
                Fill("address", address, { address = it }, "http://hub:7700", "As this phone reaches it.", keys = KeyboardType.Uri)
                Fill("client token", token, { token = it }, "a line of the hub's file", secret = true, keys = KeyboardType.Password)
                Fill("name, if you like", name, { name = it }, draft.host.ifBlank { "home" })
                Fill("tailnet key, if it has one", key, { key = it }, "tskey-auth-", "With it the app joins the hub's tailnet as a device of its own; without it, it goes over the phone's network. It is kept here, encrypted.", secret = true, keys = KeyboardType.Password)
                if (key.text.isNotBlank()) Fill("this phone's name there", host, { host = it }, HubProfile.defaultTailnetHost())
                if (forget != null || delete != null) Acts(Modifier.padding(top = 8.dp, bottom = 8.dp)) {
                    if (forget != null) Ask("join the tailnet anew") { forgetting = true }
                    if (delete != null) Ask("remove this hub", bad = true) { deleting = true }
                }
            }
            Ends(if (isNew && first) "save and connect" else "save it", enabled = draft.address.isNotBlank() && draft.token.isNotBlank()) {
                save(draft.copy(address = if ("://" in draft.address) draft.address else "http://${draft.address}"))
            }
        }
    }
    if (forgetting && forget != null) AsksFirst(
        "join the tailnet anew?",
        "For when joining fails, as the key was revoked or the device removed. This phone joins ${initial?.title}'s tailnet as a new device, with the key saved here. The old one stays there until you remove it, and until then the new one may get a name with -1 after it.",
        keep = "leave it", go = "join anew", dismiss = { forgetting = false },
    ) { forgetting = false; forget() }
    if (deleting && delete != null) AsksFirst(
        "remove $called?",
        "This phone forgets its address, token and tailnet identity. The hub itself is not touched, and a tailnet device stays there until you remove it.",
        keep = "keep it", go = "remove it", dismiss = { deleting = false },
    ) { deleting = false; delete() }
}
