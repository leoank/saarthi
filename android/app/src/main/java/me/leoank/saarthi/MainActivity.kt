package me.leoank.saarthi

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.viewmodel.compose.viewModel

class MainActivity : ComponentActivity() {
    /** A session a notification asked to open: node id and session id. */
    private val requested = mutableStateOf<Pair<String, String>?>(null)
    /** A pairing link or an invite's that the app was opened with. */
    private val paired = mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val prefs = getSharedPreferences("saarthi", 0)
        Look.load(prefs)
        take(intent)
        setContent {
            // The system's bars in the theme's light, whatever the phone's own setting: a theme is
            // chosen here (ADR-0102).
            val light = Look.palette.light
            androidx.compose.runtime.SideEffect {
                val clear = android.graphics.Color.TRANSPARENT
                val bars = if (light) SystemBarStyle.light(clear, clear) else SystemBarStyle.dark(clear)
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
            }
            SaarthiTheme {
                val notices = remember { SnackbarHostState() }
                SheetHost(notices) { App(notices, requested.value, consumed = { requested.value = null }, paired.value, pairedSeen = { paired.value = null }) }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        Push.inFront = true
    }

    override fun onPause() {
        Push.inFront = false
        super.onPause()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        take(intent)
    }

    private fun take(intent: Intent?) {
        // A hub handed over as a link (`saarthi ctl pair`, an invite): the person confirms it. Not once more as the app comes
        // back from the list of recent ones, for which Android keeps what it was opened with.
        val link = intent?.data?.takeIf { it.scheme == "saarthi" }
        if (link?.host == "session") {
            // One of the hub's page. Any page can have such a link: it shows a session of the hub that is open, and does nothing.
            val (node, session) = link.getQueryParameter("node") to link.getQueryParameter("session")
            if (node != null && session != null) requested.value = node to session
            intent.data = null
            return
        }
        if (link != null) {
            if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) paired.value = intent.dataString
            intent.data = null
            return
        }
        val node = intent?.getStringExtra("node_id") ?: return
        val session = intent.getStringExtra("session_id") ?: return
        requested.value = node to session
        intent.removeExtra("session_id")
    }
}

/** Where the person is in a workspace; each screen knows where back goes, in place of a
 *  navigation library. A session is named by ids so the screen follows the live SessionInfo. */
sealed interface Screen {
    data object Home : Screen
    /** The Machines workspace's root: the open shells and every machine (ADR-0076). */
    data object Machines : Screen
    /** [find]: words to search the session for as it opens, from a search's hit. */
    data class Session(val nodeId: String, val sessionId: String, val from: Screen = Home, val find: String? = null) : Screen
    data object More : Screen
    data object History : Screen
    data object Tokens : Screen
    /** Usage and time by project, account, model, machine or folder (ADR-0088). */
    data object Stats : Screen
    data class Health(val nodeId: String, val from: Screen) : Screen
    /** An open shell (ADR-0054), by its id in the model. */
    data class Terminal(val shellId: Int, val from: Screen) : Screen
    data class Changes(val nodeId: String, val sessionId: String, val from: Screen) : Screen
    data object Yajna : Screen
    /** Over whatever was there, on a narrow screen. */
    data object Settings : Screen
    data class Notebook(val nodeId: String, val namespace: String, val url: String) : Screen
}

/** Whether an unfolded phone gives it both panes. */
private fun Screen?.takesBoth(): Boolean = this is Screen.Session || this is Screen.Health || this is Screen.Notebook || this is Screen.Terminal || this == Screen.Stats

/** The list a screen was chosen from, which stands at its left there. */
private fun Screen.list(): Screen? = when {
    this is Screen.Health && from == Screen.Machines -> Screen.Machines
    this is Screen.Notebook -> Screen.Yajna
    this is Screen.Session && from == Screen.History -> Screen.History
    else -> null
}

/** Where a screen is, for the switcher: one key per thing open, whatever screen it was
 *  reached from. */
private fun Screen.key(): String = when (this) {
    is Screen.Session -> pageOf(nodeId, sessionId)
    is Screen.Notebook -> "n/$nodeId/$namespace/$url"
    is Screen.Terminal -> "t/$shellId"
    is Screen.Health -> "h/$nodeId"
    is Screen.Changes -> "c/$nodeId/$sessionId"
    else -> toString()
}

/** How far a screen is from its workspace's root: one that is further on is gone into. */
private fun Screen.deep(): Int = when (this) {
    Screen.Home, Screen.Machines, Screen.Yajna, Screen.More -> 0
    is Screen.Session -> from.deep() + 1
    is Screen.Health -> from.deep() + 1
    is Screen.Terminal -> from.deep() + 1
    is Screen.Changes -> from.deep() + 1
    else -> 1
}

/** Where back leads from a screen, other than to its workspace's root. */
private fun Screen.before(): Screen? = when (this) {
    is Screen.Session -> from
    is Screen.Health -> from
    is Screen.Terminal -> from
    is Screen.Changes -> from
    else -> null
}

/** A screen as a workspace shows it. */
private data class Shown(val w: Workspace, val screen: Screen) { fun key() = "$w/${screen.key()}" }

/** A pane (ADR-0076): the workspace it holds and that workspace's screens in it. */
private class Slot(w: Workspace) {
    var w by mutableStateOf(w)
    val passing = Passing(w.ordinal)
    /** What the area over its tabs is open for. */
    val opened = mutableStateOf<String?>(null)
    val screens = androidx.compose.runtime.mutableStateMapOf<Workspace, Screen>()
}

/** A pane's header on a wide screen: its workspace, bright while focused, and words that swap the
 *  panes and give this one the whole width, or, while it has it ([swap] null), split the screen
 *  again; and what else can stand beside it or be put away ([aside]). */
@Composable
private fun PaneHeader(w: Workspace, focused: Boolean, swap: (() -> Unit)?, aside: Pair<String, () -> Unit>? = null, whole: () -> Unit) {
    val m = androidx.compose.ui.Modifier
    androidx.compose.foundation.layout.Column {
        Lines(foot = 13.dp) {
            Line(m.step(29.dp), end = {
                androidx.compose.foundation.layout.Row {
                    if (swap != null) Words("swap", m.press("Swap the panes", onClick = swap).padding(horizontal = 8.dp, vertical = 14.dp), color = paint.textDim)
                    if (aside != null) Words(aside.first, m.press(onClick = aside.second).padding(horizontal = 8.dp, vertical = 14.dp), color = paint.textDim)
                    Words(if (swap != null) "whole" else "split", m.press(if (swap != null) "Give it the whole screen" else "Split the screen", onClick = whole).padding(start = 8.dp).padding(vertical = 14.dp), color = paint.textDim)
                }
            }) { Words(w.label, color = if (focused) paint.text else paint.textDim, strong = focused) }
        }
        Hairline()
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun App(
    snackbar: SnackbarHostState,
    requested: Pair<String, String>?,
    consumed: () -> Unit,
    paired: String? = null,
    pairedSeen: () -> Unit = {},
    model: HubModel = viewModel(),
) {
    val conn = model.conn
    val agents = model.agents
    // Two panes when the screen is wide enough (ADR-0076), each a slot with its workspace
    // and that workspace's screens, so a tab returns to where it was (ADR-0068) in each.
    // Folded, the focused one shows.
    val slots = remember { listOf(Slot(Workspace.Agents), Slot(Workspace.Yajna)) }
    var focus by remember { mutableStateOf(0) }
    // Whether what was gone to last takes both panes. Only going somewhere says so: a touch in the other pane
    // focuses it, and must find it where it was.
    var both by remember { mutableStateOf(false) }
    val across = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp.dp
    val wide = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp >= 600
    var full by remember { mutableStateOf(false) }
    // A session takes both panes, its steps beside it, and so does what was chosen from a list, with the
    // list at its left, unless the person split it off; the choice is remembered.
    var splitSessions by remember { mutableStateOf(conn.prefs.getBoolean("split_sessions", false)) }
    // The list beside what was chosen from it can be put away.
    var listBeside by remember { mutableStateOf(conn.prefs.getBoolean("list_beside", true)) }
    fun splitSessions(on: Boolean) { splitSessions = on; conn.prefs.edit().putBoolean("split_sessions", on).apply() }
    val split = wide && !full && (splitSessions || !(both && slots[focus].let { it.screens[it.w] }.takesBoth()))
    fun root(w: Workspace): Screen = when (w) {
        Workspace.Agents -> Screen.Home
        Workspace.Yajna -> Screen.Yajna
        Workspace.Machines -> Screen.Machines
        Workspace.More -> Screen.More
    }
    fun screenOf(w: Workspace, i: Int = focus): Screen = slots[i].screens[w] ?: root(w)
    var tab by object : kotlin.properties.ReadWriteProperty<Any?, Workspace> {
        override fun getValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>) = slots[focus].w
        override fun setValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>, value: Workspace) { slots[focus].w = value; both = screenOf(value).takesBoth() }
    }
    var screen by object : kotlin.properties.ReadWriteProperty<Any?, Screen> {
        override fun getValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>) = screenOf(tab)
        override fun setValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>, value: Screen) { slots[focus].screens[tab] = value; both = value.takesBoth() }
    }
    // Settings over whatever is showing, on the tab of the workspace in front (ADR-0076).
    var settings by remember { mutableStateOf(false) }
    var settingsFrom by remember { mutableStateOf<Workspace?>(null) }
    var settingsGoal by remember { mutableStateOf<String?>(null) }
    fun openSettings(from: Workspace? = tab) {
        settingsFrom = from
        settings = true
    }
    // What is open across the workspaces, most recent first, and where a sideways swipe
    // along the bar has stepped to (ADR-0076).
    val places = remember { androidx.compose.runtime.mutableStateListOf<Place>() }
    var stepping by remember { mutableStateOf(false) }
    var switcher by remember { mutableStateOf(false) }
    var needs by remember { mutableStateOf(false) }

    /** Goes to [p] in its workspace, in the focused pane or with [other] the other one; a
     *  session is opened again if it was let go. */
    fun go(p: Place, step: Boolean = false, other: Boolean = false) {
        (p.screen as? Screen.Session)?.let { s ->
            if (agents.opened(s.nodeId, s.sessionId) == null) conn.session(s.nodeId, s.sessionId)?.let { agents.open(it) }
        }
        stepping = step
        settings = false
        val slot = slots[if (other && split) 1 - focus else focus]
        slot.w = p.w
        slot.screens[p.w] = p.screen
        if (slot == slots[focus]) both = p.screen.takesBoth()
    }
    fun step(by: Int) {
        val list = places.filter { model.label(it) != null }
        if (list.isEmpty()) return
        val at = list.indexOfFirst { it.w == tab && it.screen.key() == screen.key() }
        val to = if (at < 0) (if (by > 0) 0 else return) else (at + by).coerceIn(0, list.size - 1)
        if (to != at) go(list[to], step = true)
    }
    fun drop(p: Place) {
        places.removeAll { it.screen.key() == p.screen.key() }
        when (val s = p.screen) {
            is Screen.Terminal -> model.machines.shell(s.shellId)?.let { model.machines.closeShell(it) }
            is Screen.Session -> agents.opened(s.nodeId, s.sessionId)?.let { agents.close(it) }
            else -> {}
        }
        for (slot in slots) if ((slot.screens[p.w] ?: root(p.w)).key() == p.screen.key()) slot.screens[p.w] = root(p.w)
    }
    // A machine's health is in Machines (ADR-0076), from wherever it is asked for.
    fun showHealth(nodeId: String) {
        settings = false
        tab = Workspace.Machines
        screen = Screen.Health(nodeId, Screen.Machines)
    }
    fun switchTo(w: Workspace) {
        // A second tap on the current tab goes to its root.
        if (w == tab && !settings) screen = root(w) else tab = w
        settings = false
    }
    // Each thing opened goes to the front of the switcher, unless a swipe stepped to it.
    LaunchedEffect(tab, screenOf(tab)) {
        val s = screenOf(tab)
        if (!s.isPlace()) return@LaunchedEffect
        if (stepping) { stepping = false; return@LaunchedEffect }
        places.removeAll { it.screen.key() == s.key() }
        places.add(0, Place(tab, s))
    }
    LaunchedEffect(Unit) { conn.messages.collect { snackbar.showSnackbar(it) } }
    LifecycleResumeEffect(Unit) {
        conn.resumed()
        onPauseOrDispose { }
    }

    // The clock of the tabs, one to a pane.
    fun front(i: Int) = if (settings) Workspace.More else slots[i].w
    androidx.compose.runtime.SideEffect { for (i in slots.indices) slots[i].passing.way.go(front(i).ordinal.toFloat()) }
    for (slot in slots) slot.passing.way.Runs()

    // A cold start shows the boot log until the hub answers; with no hub set up, or when
    // the person leaves a failed start for Settings, the app goes on to Settings.
    var booted by remember { mutableStateOf(false) }
    // A first run goes from the boot log to Settings; once its first hub connects, Home.
    var firstRun by remember { mutableStateOf(false) }
    LaunchedEffect(firstRun, conn.link, conn.demo) {
        if (firstRun && conn.link == Link.Connected && conn.demo == null) {
            tab = Workspace.Agents
            screen = Screen.Home
            settings = false
            firstRun = false
        }
    }
    // A pairing link goes to Settings, where the hub it holds waits to be added.
    LaunchedEffect(paired) {
        val link = paired ?: return@LaunchedEffect
        if (conn.joinFrom(link)) {
            if (conn.hubs.isEmpty()) openSettings(null)
            booted = true
            firstRun = conn.hubs.isEmpty()
        } else if (conn.pairFrom(link)) {
            openSettings(null)
            booted = true
            firstRun = conn.hubs.isEmpty()
        } else conn.say("That link is neither an invite nor a pairing link")
        pairedSeen()
    }
    if (!booted) {
        BootScreen(
            model.bootLog,
            retry = { model.retryBoot() },
            settings = { openSettings(null); booted = true },
            finished = {
                if (model.bootLog.state == BootLog.State.NoHub) {
                    openSettings(null)
                    firstRun = true
                }
                booted = true
            },
        )
        return
    }
    // Once connected, and again with each hub switched to: register for notifications
    // with the phone's distributor.
    val activity = LocalActivity.current
    val connected = conn.link == Link.Connected && conn.demo == null
    LaunchedEffect(connected, conn.activeId) {
        if (connected) activity?.let {
            Push.start(it)
            // Notifications held from the hub itself, the push server the fallback (ADR-0075).
            LinkService.start(it)
        }
    }

    // A notification tap lands on its session once the lists are in; a usage alert, which
    // has none, on the node's health.
    LaunchedEffect(requested, conn.sessions.size) {
        val (node, id) = requested ?: return@LaunchedEffect
        if (id.isEmpty()) {
            showHealth(node)
            consumed()
            return@LaunchedEffect
        }
        conn.session(node, id) ?: return@LaunchedEffect
        go(Place(Workspace.Agents, Screen.Session(node, id)))
        consumed()
    }

    // A session just spawned from here opens once the watch has listed it.
    var spawned by remember { mutableStateOf<Pair<String, String>?>(null) }
    // Where back from it goes: home, or the notebooks for a new project.
    var spawnedFrom by remember { mutableStateOf<Screen>(Screen.Home) }
    LaunchedEffect(spawned, conn.sessions.size) {
        val (node, id) = spawned ?: return@LaunchedEffect
        val s = conn.session(node, id) ?: return@LaunchedEffect
        agents.open(s)
        val from = spawnedFrom
        // A notebook's new project opens in Agents, back going to the notebooks.
        go(Place(Workspace.Agents, Screen.Session(node, id, if (from == Screen.Yajna) Screen.Home else from)))
        spawned = null
        spawnedFrom = Screen.Home
    }

    // Back closes Settings, then leaves a screen for where it came from, a workspace's root
    // for Agents, and Agents for the phone; from Settings with no hub there is nowhere to go
    // back to.
    val atRoot = screen == root(tab)
    val noHub = conn.hubs.isEmpty() && conn.demo == null
    BackHandler(enabled = if (settings) !noHub else !(atRoot && tab == Workspace.Agents)) {
        if (settings) {
            settings = false
            return@BackHandler
        }
        if (atRoot) {
            switchTo(Workspace.Agents)
            return@BackHandler
        }
        screen = when (val s = screen) {
            is Screen.Health -> s.from
            is Screen.Terminal -> s.from
            is Screen.Changes -> s.from
            is Screen.Notebook -> Screen.Yajna
            is Screen.Session -> s.from
            else -> root(tab)
        }
    }

    // What the area over the tabs begins, by the place under it. A touch on it focuses its pane first,
    // so that what it opens is this pane's.
    val session = newSession(agents) { node, id -> spawned = node to id }
    val project = remember { NewProject(model.yajna) { node, id -> spawnedFrom = Screen.Yajna; spawned = node to id } }
    val shell = remember { NewShell(model.machines) { screen = Screen.Terminal(it.id, screenOf(Workspace.Machines)) } }
    val setting = searchSettings(
        model, go = { part, goal -> openSettings(part); settingsGoal = goal },
        openAccounts = { settings = false; tab = Workspace.More; screen = Screen.Tokens }, openStats = { settings = false; tab = Workspace.More; screen = Screen.Stats },
    )
    @Composable
    fun deed(w: Workspace, s: Screen): Deed? = when (s) {
        // They have a line of their own at the foot, or at the head.
        is Screen.Session, is Screen.Changes, is Screen.Terminal, Screen.History -> null
        is Screen.Notebook -> project.deed(s.nodeId to s.url)
        is Screen.Health -> shell.deed(s.nodeId)
        else -> when (w) {
            Workspace.Agents -> session
            Workspace.Yajna -> project.deed()
            Workspace.Machines -> shell.deed()
            Workspace.More -> setting
        }
    }
    @Composable
    fun Over(i: Int, width: Dp, chosen: Screen? = null, content: @Composable () -> Unit) =
        Page(width) { Area(Workspace.entries.map { deed(it, if (settings) Screen.More else screenOf(it, i).let { s -> if (s == chosen && s is Screen.Session) s.list() ?: s else s }) }, front(i).ordinal, slots[i].passing, slots[i].opened, snackbar, content) }

    @Composable
    fun Settings() = SettingsScreen(
        model, snackbar,
        back = if (noHub) null else ({ settings = false }),
        tryDemo = { conn.startDemo(); tab = Workspace.Agents; screen = Screen.Home; settings = false },
        start = settingsFrom,
        openAccounts = { settings = false; tab = Workspace.More; screen = Screen.Tokens },
        openStats = { settings = false; tab = Workspace.More; screen = Screen.Stats },
        wide = wide,
        goal = settingsGoal, reached = { settingsGoal = null },
    )

    /** A screen in pane [i], the back stack of its workspace [w] moving as it is used. [here] is what was chosen
     *  from it and stands at its right, [beside] says that its own list stands at its left. */
    @Composable
    fun Place(i: Int, w: Workspace, s: Screen, here: Screen? = null, beside: Boolean = false, leaving: () -> Boolean = { false }) {
        // A page that goes leads nowhere any more.
        fun set(x: Screen) { if (leaving()) return; slots[i].screens[w] = x; if (i == focus) both = x.takesBoth() }
            when (s) {
                Screen.Home -> HomeScreen(
                    agents, snackbar,
                    openSession = {
                        agents.open(it)
                        set(Screen.Session(it.nodeId, it.id))
                    },
                    openHistory = { set(Screen.History) },
                    openSettings = { openSettings(null) },
                    openAccounts = { set(Screen.Tokens) },
                )
                Screen.More -> MoreScreen(settings = { openSettings(null) }, history = { set(Screen.History) })
                Screen.Machines -> MachinesScreen(
                    model.machines, (here as? Screen.Health)?.nodeId,
                    open = { set(Screen.Health(it.id, Screen.Machines)) },
                    openShell = { set(Screen.Terminal(it.id, Screen.Machines)) },
                    openAccounts = { set(Screen.Tokens) },
                )
                Screen.Yajna -> NotebooksScreen(
                    model.yajna, snackbar,
                    openAccounts = { set(Screen.Tokens) },
                    here = (here as? Screen.Notebook)?.let { it.nodeId + it.url },
                    open = { set(Screen.Notebook(it.nodeId, it.namespace, it.url)) },
                )
                is Screen.Notebook -> key(s.key()) {
                    NotebookScreen(
                        model.yajna, snackbar, s.nodeId, s.namespace, s.url,
                        back = { set(Screen.Yajna) },
                    )
                }
                Screen.History -> HistoryScreen(
                    agents, snackbar,
                    back = { set(root(w)) },
                    here = (here as? Screen.Session)?.let { agents.opened(it.nodeId, it.sessionId)?.session },
                    openSession = { found, words ->
                        agents.open(found)
                        set(Screen.Session(found.nodeId, found.id, Screen.History, words))
                    },
                )
                is Screen.Session -> if (agents.opened(s.nodeId, s.sessionId) == null) {
                    // Dropped from memory while away (ADR-0076): opened again while it runs.
                    LaunchedEffect(s) { conn.session(s.nodeId, s.sessionId)?.let { agents.open(it) } ?: run { set(s.from) } }
                // Another session is another screen: nothing asked, opened or begun over one is there over the next.
                } else key(s.key()) { SessionScreen(
                    agents, snackbar, s.nodeId, s.sessionId, s.find,
                    back = { set(s.from) },
                    openHealth = { showHealth(s.nodeId) },
                    openChanges = { set(Screen.Changes(s.nodeId, s.sessionId, s)) },
                    openSession = { id -> spawnedFrom = s.from; spawned = s.nodeId to id },
                    openForked = { node, id -> spawnedFrom = s.from; spawned = node to id },
                    // To and fro between two is not a way that grows.
                    openKin = { k -> agents.open(k); set((s.from as? Screen.Session)?.takeIf { it.sessionId == k.id } ?: Screen.Session(k.nodeId, k.id, s)) },
                    wide = wide && !split && !beside,
                ) }
                is Screen.Health -> key(s.key()) { HealthScreen(
                    model.machines, snackbar, s.nodeId, back = { set(s.from) },
                    // Back from it is this machine again.
                    openSession = { agents.open(it); set(Screen.Session(it.nodeId, it.id, s)) },
                    openShell = { set(Screen.Terminal(it.id, s)) },
                ) }
                is Screen.Terminal -> model.machines.shell(s.shellId)?.let { shell ->
                    key(s.key()) { TerminalScreen(model.machines, shell, back = { set(s.from) }, close = { model.machines.closeShell(shell); set(s.from) }) }
                } ?: LaunchedEffect(s) { set(s.from) }
                is Screen.Changes -> key(s.key()) { ChangesScreen(agents, s.nodeId, s.sessionId, back = { set(s.from) }) }
                Screen.Settings -> Settings()
                Screen.Tokens -> TokensScreen(conn, snackbar, back = { set(root(w)) })
                Screen.Stats -> StatsScreen(agents, snackbar, back = { set(root(w)) }, wide = wide && !split)
            }
    }

    // What a pane shows moves with it when the phone is folded, a list comes beside it or the panes split: what
    // was begun there, how far it was read and what stands open over it stay.
    val place by rememberUpdatedState<(Int, Shown, Boolean, () -> Boolean) -> @Composable () -> Unit> { i, at, beside, leaving -> { Place(i, at.w, at.screen, beside = beside, leaving = leaving) } }
    // What was gone through to come to where each tab is, that first.
    fun near(i: Int) = (listOf(slots[i].w) + Workspace.entries).distinct().flatMap { w -> generateSequence(screenOf(w, i)) { s -> if (s == root(w)) null else s.before() ?: root(w) }.map { Shown(w, it) } }
    val kept = remember { slots.indices.map { i -> movableContentOf<Shown, Boolean> { at, beside ->
        Pages(
            at, Shown::key, { it.screen.deep() },
            // Those that show what streams or runs begin at its end.
            stays = { it.screen !is Screen.Session && it.screen !is Screen.Terminal && it.screen !is Screen.Changes && it.screen != Screen.Settings },
            pane = { it.screen is Screen.Session },
            title = { (it.screen as? Screen.Session)?.let { s -> model.conn.session(s.nodeId, s.sessionId)?.title()?.let { t -> pageOf(s.nodeId, s.sessionId) to t } } },
            near = near(i), ahead = !wide, anew = listOf(beside, wide, split, noHub),
        ) { x, leaving -> place(i, x, beside, leaving) }
    } } }

    @Composable
    fun Pane(i: Int) {
        val s = if (settings && !wide) Screen.Settings else screenOf(slots[i].w, i)
        val at = Shown(if (settings && !wide) Workspace.More else slots[i].w, s)
        val width = if (split) across / 2 else across
        val list = if (wide && !split && listBeside) s.list() else null
        if (list == null) { Over(i, width) { kept[i](at, false) }; return }
        androidx.compose.foundation.layout.Row(androidx.compose.ui.Modifier.fillMaxSize()) {
            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.weight(1f)) { Over(i, width / 2, s) { Place(i, slots[i].w, list, here = s) } }
            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(1.dp).fillMaxHeight().background(paint.rule))
            androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.weight(1f)) { Page(width / 2) { kept[i](at, true) } }
        }
    }

    // The tabs are on every screen but a session's and a shell's, whose foot is the prompt's or the keys' (ADR-0102, where
    // ADR-0076 had them on each); split, they stay, as the other pane has no other way. Frame has
    // them step aside while the keyboard is up.
    val inSession = !settings && !split && screenOf(tab).let { it is Screen.Terminal || it is Screen.Session && (it.list() == null || !wide || !listBeside) }
    val foot: @Composable () -> Unit = {
        Tabs(
            if (settings) Workspace.More else tab,
            conn.pending.map { it.nodeId to it.sessionId }.distinct().size,
            ::switchTo,
            answer = { needs = true },
            switcher = { switcher = true },
            step = ::step,
            // Held, a tab opens its workspace in the other pane.
            hold = { w -> if (split) slots[1 - focus].w = w },
            panes = if (split) slots.mapIndexed { i, sl -> sl.w to if (i == 0) "L" else "R" }.groupBy({ it.first }, { it.second }).mapValues { it.value.joinToString("") } else emptyMap(),
        )
    }
    // Whatever has a name has a seal, given in the hub's order as its page does, and kept.
    val seals = remember { Seals(conn.prefs) }
    val names = mapOf(SealKind.Machine to conn.nodes.map { it.name }, SealKind.Account to conn.claudeTokens.sortedBy { it.firstSeenMs }.map { it.name })
    // Every page's and every sheet's, whoever shows it.
    val wrap = remember(agents.wrap) { Wrap(agents.wrap, agents::toggleWrap) }
    // The same as long as it does the same: were it another, all that is under it would be made anew with it.
    val steps by rememberUpdatedState(::step)
    val swipes = remember { androidx.compose.ui.Modifier.barGestures({ switcher = true }, { steps(it) }) }
    CompositionLocalProvider(LocalSeals provides remember(names) { seals.of(names) }, LocalWrap provides wrap, LocalFoot provides swipes) {
        Frame(if (inSession) null else ({ slots[focus].passing.way.at }), foot = if (inSession) null else foot) {
            if (settings && wide) Over(focus, across) { androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.comes()) { Settings() } } else if (wide && !split) androidx.compose.foundation.layout.Column(androidx.compose.ui.Modifier.fillMaxSize()) {
                val session = screen is Screen.Session
                PaneHeader(
                    slots[focus].w, focused = true, swap = null,
                    aside = when {
                        screen.list() != null -> (if (listBeside) "hide list" else "show list") to { listBeside = !listBeside; conn.prefs.edit().putBoolean("list_beside", listBeside).apply() }
                        session -> (if (agents.stepsBeside) "hide steps" else "show steps") to { agents.showStepsBeside(!agents.stepsBeside) }
                        else -> null
                    },
                    whole = { if (screen.takesBoth()) splitSessions(true); full = false },
                )
                androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.weight(1f).consumeWindowInsets(androidx.compose.foundation.layout.WindowInsets.statusBars)) { Pane(focus) }
            } else if (!split) Pane(focus) else androidx.compose.foundation.layout.Row(androidx.compose.ui.Modifier.fillMaxSize()) {
                for (i in slots.indices) {
                    if (i > 0) androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.width(1.dp).fillMaxHeight().background(paint.rule))
                    androidx.compose.foundation.layout.Column(
                        androidx.compose.ui.Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            // A touch anywhere in a pane focuses it, the touch going on.
                            .pointerInput(i) {
                                awaitEachGesture {
                                    awaitFirstDown(requireUnconsumed = false, pass = androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                                    focus = i
                                }
                            },
                    ) {
                        PaneHeader(
                            slots[i].w, focused = i == focus,
                            swap = {
                                val (a, b) = slots
                                val w = a.w; a.w = b.w; b.w = w
                                val m = a.screens.toMap(); a.screens.clear(); a.screens.putAll(b.screens); b.screens.clear(); b.screens.putAll(m)
                                focus = 1 - focus
                            },
                            whole = { focus = i; both = screen.takesBoth(); if (both) splitSessions(false) else full = true },
                        )
                        androidx.compose.foundation.layout.Box(androidx.compose.ui.Modifier.weight(1f).consumeWindowInsets(androidx.compose.foundation.layout.WindowInsets.statusBars)) { Pane(i) }
                    }
                }
            }
        }
        if (switcher) SwitcherSheet(
            model, places, places.firstOrNull { it.w == tab && it.screen.key() == screen.key() },
            go = { switcher = false; go(it) },
            goOther = if (split) ({ switcher = false; go(it, other = true) }) else null,
            close = { drop(it) },
            dismiss = { switcher = false },
        )
        conn.joining?.let { JoinSheet(conn, it) }
        if (needs) NeedsYouSheet(
            model,
            open = { node, id -> needs = false; go(Place(Workspace.Agents, Screen.Session(node, id))) },
            dismiss = { needs = false },
        )
    }
}
