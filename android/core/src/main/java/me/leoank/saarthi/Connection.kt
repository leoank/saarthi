package me.leoank.saarthi

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.saarthi_core.ModelList
import uniffi.saarthi_core.Change
import uniffi.saarthi_core.ClaudeTokenInfo
import uniffi.saarthi_core.CoreException
import uniffi.saarthi_core.Demo
import uniffi.saarthi_core.DraftInfo
import uniffi.saarthi_core.Hub
import uniffi.saarthi_core.HubState
import uniffi.saarthi_core.ModelChoice
import uniffi.saarthi_core.ModelInfo
import uniffi.saarthi_core.JoinException
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.QuotaInfo
import uniffi.saarthi_core.joinLink
import uniffi.saarthi_core.quotaAmount
import uniffi.saarthi_core.quotaSubject
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.WeekInfo
import uniffi.saarthi_core.StateListener
import uniffi.saarthi_core.demo as recordedDemo
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.StartWith

/** How long a dropped link goes unmentioned while nothing waits on it. */
const val QUIET_RECONNECT_MS = 4_000L

/** Where the connection to the hub stands. */
enum class Link { Disconnected, Connecting, Connected, Reconnecting }

/** What every workspace shares (ADR-0077): the hubs set up on this phone, the connection to
 *  the active one, and what the core tells of it, the machines, the sessions and the requests
 *  waiting on the owner; the demo, pairing, the Claude tokens and the notices shown. The
 *  core's listeners call from its own threads; every change is applied on the main thread,
 *  where Compose reads it. The core makes a link that broke again by itself. */
class Connection(val app: Application, val scope: CoroutineScope) {
    val prefs = app.getSharedPreferences("saarthi", 0)

    private val store = HubStore(prefs)
    /** The hubs set up on this phone, and the one the app connects to. */
    val hubs = mutableStateListOf<HubProfile>().apply { addAll(store.load()) }
    var activeId by mutableStateOf(store.active(hubs))
        private set
    val active: HubProfile?
        get() = hubs.firstOrNull { it.id == activeId }

    var link by mutableStateOf(Link.Disconnected)
        private set
    /** Why the last connection attempt failed, for the settings screen. */
    var connectError by mutableStateOf<String?>(null)
        private set

    /** One-off outcomes to show briefly: a refusal's reason, a confirmation, an error. */
    private val notices = Channel<String>(Channel.BUFFERED)
    val messages = notices.receiveAsFlow()

    /** The tailnet this phone reaches the hub over, by the hub's name for it, empty for
     *  plain TCP (ADR-0076); null while not connected, or in the demo. */
    var tailnet by mutableStateOf<String?>(null)
        private set

    /** This phone as a launcher, `client:<name>` as a session's `launchedBy` names it; empty
     *  while not connected or from an older hub (phase PHS-20261126-f3e51h item 6). */
    var you by mutableStateOf("")
        private set

    val nodes = mutableStateListOf<NodeInfo>()
    val sessions = mutableStateListOf<SessionInfo>()
    val pending = mutableStateListOf<PendingInfo>()

    /** The named Claude tokens the hub holds (ADR-0039), with their expiry and the usage
     *  last seen under each; empty when it holds none or is older than this app. */
    val claudeTokens = mutableStateListOf<ClaudeTokenInfo>()
    /** The quotas on them that this phone may see (ADR-0111). */
    val quotas = mutableStateListOf<QuotaInfo>()
    /** Whose the week was, of the accounts that have a quota (ADR-0113). */
    val weeks = mutableStateListOf<WeekInfo>()
    /** Each account's models as the hub lists them from the Models API (ADR-0093), by
     *  account; empty until loaded, and then the pickers offer the aliases only. */
    val models = mutableStateMapOf<String, List<ModelInfo>>()
    /** A draft prompt as the hub says it (phase PHS-20261214-rk9bm8 item 7); without ids, this person's new-session form's. */
    var onDraft: (DraftInfo) -> Unit = {}

    /** A reconnect that has gone on long enough to mention. */
    private var reconnectLong by mutableStateOf(false)

    /** Whether something waits on the link (a prompt on its way), set by the workspaces. */
    var waiting: () -> Boolean = { false }

    /** Whether to say the link is down: a drop is often over within a second or two, so
     *  only after [QUIET_RECONNECT_MS], or at once while something waits on the link. */
    val reconnecting: Boolean
        get() = link == Link.Reconnecting && (reconnectLong || waiting())

    private var hub: Hub? = null
    /** The live connection, for what calls the core itself (the notebooks' web view);
     *  null while not connected. */
    val connection: Hub?
        get() = hub
    private var state: HubState? = null
    private var mention: Job? = null

    /** What the workspaces do when the link is there, at first and again after it broke; when the
     *  connection is given up (what it listed dropped); and when another hub becomes active. */
    private val connected = ArrayList<suspend (Hub) -> Unit>()
    private val dropped = ArrayList<() -> Unit>()
    private val switching = ArrayList<() -> Unit>()
    fun onConnected(block: suspend (Hub) -> Unit) { connected += block }
    fun onDropped(block: () -> Unit) { dropped += block }
    fun onSwitch(block: () -> Unit) { switching += block }

    /** The active hub's name, for titles. */
    val hubName: String
        get() = if (demo != null) "Demo · add a hub in Settings" else active?.title ?: "no hub"

    /** A hub from a pairing link, waiting for the person to look at it and add it. */
    var pairing by mutableStateOf<HubProfile?>(null)

    /** Reads a `saarthi://pair` link from `saarthi ctl pair` into [pairing]; false when it
     *  is not one. */
    fun pairFrom(link: String): Boolean {
        val uri = runCatching { android.net.Uri.parse(link.trim()) }.getOrNull() ?: return false
        if (uri.scheme != "saarthi" || uri.host != "pair") return false
        // Anybody can make such a link: an address with something in it that does not show is one that leads nowhere.
        val address = shownName(uri.getQueryParameter("address").orEmpty())
        val token = uri.getQueryParameter("token").orEmpty()
        if (address.isBlank() || token.isBlank()) return false
        pairing = HubProfile(
            name = shownName(uri.getQueryParameter("name").orEmpty()),
            address = address,
            token = token,
            tailnetKey = uri.getQueryParameter("tailnet_key").orEmpty(),
        )
        return true
    }

    /** An invite that the person is asked about. */
    var joining by mutableStateOf<Joining?>(null)
        private set

    /** Reads an invite's link (ADR-0109) into [joining]; false when it is none, and what is wrong with one is said. */
    fun joinFrom(link: String): Boolean {
        if (!link.trim().startsWith("saarthi://join")) return false
        val it = try { joinLink(link) } catch (e: JoinException) { say(e.message.orEmpty().replaceFirstChar { it.uppercase() }); return true }
        leaveJoining()
        joining = Joining(link.trim(), it, app, scope, kept = { store.asked }, keep = { a -> store.asked = a }) { h ->
            joining = null
            saveHub(h)
            if (activeId != h.id) activate(h.id)
            say("Joined ${h.title}")
        }
        return true
    }

    fun leaveJoining() {
        joining?.leave()
        joining = null
    }

    /** The demo (phase PHS-20261117-f22kxe item 13): a recorded session to look around in,
     *  with no hub; null outside it. */
    var demo by mutableStateOf<Demo?>(null)
        private set

    fun startDemo() {
        val recording = runCatching { app.assets.open("demo.json").bufferedReader().use { it.readText() } }
        val d = recording.mapCatching { recordedDemo(it, System.currentTimeMillis()) }.getOrElse { say("The demo did not load: ${it.message}"); return }
        disconnect()
        demo = d
        nodes.replaceAll(listOf(d.node))
        sessions.replaceAll(listOf(d.session))
        pending.clear()
        link = Link.Connected
    }

    private fun leaveDemo() {
        if (demo == null) return
        demo = null
        nodes.clear()
        sessions.clear()
        dropped.forEach { it() }
        link = Link.Disconnected
    }

    /** Adds or replaces a hub. The first one becomes active; a change to the active one
     *  reconnects with it. */
    fun saveHub(saved: HubProfile) {
        val at = hubs.indexOfFirst { it.id == saved.id }
        // A new key is for a new login: with its state, the old identity would never use it.
        val was = hubs.getOrNull(at)
        val h = if (was != null && was.viaTailnet && saved.viaTailnet && was.tailnetKey != saved.tailnetKey) {
            was.tailnetDir(app).deleteRecursively()
            saved.freshTailnet()
        } else saved
        if (at >= 0) hubs[at] = h else hubs.add(h)
        if (activeId == null || activeId == h.id) activate(h.id) else store.save(hubs, activeId)
    }

    /** Forgets this phone's tailnet identity for a hub: the next connect joins as a new
     *  device with the hub's key. The old device stays in the tailnet until removed there. */
    fun forgetTailnet(id: String) {
        val h = hubs.firstOrNull { it.id == id } ?: return
        h.tailnetDir(app).deleteRecursively()
        val fresh = h.freshTailnet()
        hubs[hubs.indexOf(h)] = fresh
        if (activeId == id) activate(id) else store.save(hubs, activeId)
        say("A new tailnet identity for ${fresh.title}: it joins with the hub's key on the next connect")
    }

    fun removeHub(id: String) {
        hubs.firstOrNull { it.id == id }?.tailnetDirs(app)?.forEach { it.deleteRecursively() }
        hubs.removeAll { it.id == id }
        if (activeId == id) activate(hubs.firstOrNull()?.id) else store.save(hubs, activeId)
    }

    /** Makes a hub the one the app connects to, and connects to it. */
    fun activate(id: String?) {
        switching.forEach { it() }
        leaveDemo()
        activeId = id
        store.save(hubs, id)
        disconnect()
        connectError = null
        if (id != null) connect()
    }

    fun connect() {
        if (active == null) return
        scope.launch {
            link = Link.Connecting
            connectError = null
            try {
                establish()
            } catch (e: Exception) {
                connectError = describe(e)
                link = Link.Disconnected
            }
        }
    }

    /** [connect], awaited: null once connected, else why not. For the boot log. */
    suspend fun connectNow(): String? {
        link = Link.Connecting
        connectError = null
        return try {
            establish()
            null
        } catch (e: Exception) {
            describe(e).also {
                connectError = it
                link = Link.Disconnected
            }
        }
    }

    fun disconnect() {
        state?.stop(); state?.close(); state = null
        dropped.forEach { it() }
        hub?.close(); hub = null
        link = Link.Disconnected
        tailnet = null
        you = ""
        nodes.clear(); sessions.clear(); pending.clear()
    }

    /** Opens the connection and has all there is told: from then on the core tells what changes, and makes the link
     *  again when it breaks. The old hub object goes first: a command while the new connection is being made must see
     *  "not connected", not a destroyed object. */
    suspend fun establish() {
        state?.let { state = null; it.stop(); it.close() }
        hub?.let { old -> hub = null; old.close() }
        val way = active!!
        val h = way.connect(app)
        hub = h
        tailnet = h.tailnet()
        you = h.you()
        val whom = shownName(h.person())
        hubs.indexOfFirst { it.id == way.id && it.person != whom }.takeIf { it >= 0 }?.let {
            hubs[it] = hubs[it].copy(person = whom)
            store.save(hubs, activeId)
        }
        nodes.clear(); sessions.clear(); pending.clear()
        val s = HubState.follow(h, object : StateListener {
            override fun onChange(change: Change) = onMain { if (hub === h) traced("news") { apply(change) } }
        })
        state = s
        s.ready()
        runCatching { s.loadAccounts() }
    }

    /** The link broke, which the core mends. */
    private fun lost(why: String) {
        if (link != Link.Connected) return
        connectError = why
        link = Link.Reconnecting
        mention = scope.launch {
            delay(QUIET_RECONNECT_MS)
            reconnectLong = true
        }
    }

    private fun linked() {
        val h = hub ?: return
        mention?.cancel()
        reconnectLong = false
        connectError = null
        link = Link.Connected
        scope.launch {
            connected.forEach { it(h) }
        }
        loadAccounts()
    }

    /** The accounts with their windows as they are now, which nothing else tells of. */
    fun loadAccounts() {
        val s = state ?: return
        scope.launch { runCatching { s.loadAccounts() } }
    }

    /** The quotas as they stand now. */
    fun loadQuotas() {
        val s = state ?: return
        scope.launch { runCatching { s.loadQuotas() } }
    }

    /** Raises a quota; [done] tells whether it went through. */
    fun raiseQuota(q: QuotaInfo, most: Double, done: (Boolean) -> Unit) = withHub({ through -> loadQuotas(); done(through) }) { h ->
        h.raiseQuota(q.id, most)
        say("${quotaSubject(q)} may use ${quotaAmount(q, most)} of ${q.account}")
    }

    /** Called when the app comes to the front: everything is asked for anew at once, instead of waiting for the next
     *  try, or for a dead link to be noticed. */
    fun resumed() {
        state?.lookAgain()
    }

    /** A pull down on a list, as in a mail app: the lists again while connected, else a
     *  connection now instead of waiting out a backoff. */
    fun pull() = if (link == Link.Disconnected) connect() else resumed()

    private fun apply(change: Change) {
        when (change) {
            is Change.Node -> nodes.upsert(change.node) { it.id == change.node.id }
            is Change.Session -> {
                val s = change.session
                if (s.endedMs != null) sessions.removeAll { it.id == s.id }
                else sessions.upsert(s) { it.id == s.id }
            }
            is Change.PendingOpened -> pending.upsert(change.pending) { it.id == change.pending.id }
            is Change.PendingClosed -> pending.removeAll { it.id == change.pendingId }
            is Change.NodeLeft -> nodes.removeAll { it.id == change.nodeId }
            is Change.SessionLeft -> {
                sessions.removeAll { it.id == change.sessionId }
                pending.removeAll { it.sessionId == change.sessionId }
            }
            is Change.Accounts -> claudeTokens.replaceAll(change.accounts)
            is Change.Quotas -> {
                quotas.replaceAll(change.quotas)
                weeks.replaceAll(change.weeks)
            }
            is Change.Models -> models[change.account] = change.models
            is Change.Ready -> linked()
            is Change.Away -> lost(change.why)
            is Change.Over -> {
                disconnect()
                connectError = change.why
            }
            is Change.Draft -> onDraft(change.draft)
        }
    }

    fun node(id: String): NodeInfo? = nodes.firstOrNull { it.id == id }

    /** The app a session is of: it runs on that app's own node, or the app began it, or the first of those that began it.
     *  Empty for a person's. */
    fun appOf(s: SessionInfo): String = nodes.firstOrNull { it.app.isNotEmpty() && (it.id == s.nodeId || "client:" + it.appName in listOf(s.launchedBy, s.launchedFirst)) }?.appName.orEmpty()

    fun session(nodeId: String, id: String): SessionInfo? = sessions.firstOrNull { it.nodeId == nodeId && it.id == id }

    /** Starts a headless session on a node (ADR-0034), idle when [prompt] is blank and in a
     *  directory made first when [create] asks, in claude's permission [mode] (empty for the
     *  user's default), under the node's launch [profile] (empty for its own user); [opened]
     *  gets its id once the node has started it. A notebook starts one too, so it is here. */
    /** [claudeToken]: null for the node's default, empty for its own login (ADR-0039). */
    fun spawn(nodeId: String, cwd: String, prompt: String, model: String, create: Boolean, mode: String, profile: String, claudeToken: String?, labels: Map<String, String> = emptyMap(), harness: String = "", taken: (Boolean) -> Unit = {}, opened: (String) -> Unit) =
        withHub(taken) { h ->
            val what = listOf("start", nodeId, cwd, prompt, model, mode, profile, claudeToken, labels, harness).joinToString("\n")
            opened(once(what) { id -> h.spawn(StartWith(nodeId, cwd.trim(), prompt.trim(), model, create, mode, profile, claudeToken, labels, harness, id)) })
        }

    /** Sets a token's expiry by hand; 0 goes back to a year after the hub first saw it. */
    fun setClaudeTokenExpiry(name: String, expiresMs: Long) = withHub { h ->
        h.setClaudeTokenExpiry(name, expiresMs).let { t -> claudeTokens.upsert(t) { it.name == t.name } }
    }

    /** The accounts' model lists again, unless they were asked for a moment ago: quietly, as a
     *  picker opens; without them the pickers offer the aliases (ADR-0093). */
    fun loadModels() {
        val s = state ?: return
        scope.launch { runCatching { s.loadModels() } }
    }

    /** A picker's lines for sessions under [account] (ADR-0093): Claude Code's default, the
     *  aliases, and with the account's own list the model each names and the models. Never another account's: what that
     *  has this one may not. */
    fun modelChoices(account: String): List<ModelChoice> = uniffi.saarthi_core.modelChoices(models[account].orEmpty())

    /** What there is to pick from for a start and for a session, by what it was asked for: there at once when it is opened
     *  again, while it is asked anew. */
    private val lists = mutableStateMapOf<String, ModelList>()

    /** The models of an agent on a machine, under [account]; null for what is usual there, empty for the machine's own login. */
    fun startModels(nodeId: String, harness: String, account: String?): ModelList = lists["$nodeId\n$harness\n$account"] ?: aliases(harness, account.orEmpty(), "")

    suspend fun loadStartModels(nodeId: String, harness: String, account: String?) = load("$nodeId\n$harness\n$account", harness, account.orEmpty()) { it.modelsForStart(nodeId, harness, account) }

    /** Those that a session can be switched to. */
    fun sessionModels(s: SessionInfo): ModelList = lists[s.id] ?: aliases(s.harness, s.claudeToken, "")

    suspend fun loadSessionModels(s: SessionInfo) = load(s.id, s.harness, s.claudeToken) { it.modelsOfSession(s.id, s.harness) }

    private suspend fun load(key: String, harness: String, account: String, ask: suspend (Hub) -> ModelList) {
        val h = hub ?: return
        lists.keep(key, try {
            ask(h)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            aliases(harness, account, describe(e))
        })
    }

    /** What is known without asking: Claude Code's aliases, and of another agent nothing. */
    private fun aliases(harness: String, account: String, why: String) =
        ModelList(if (harness.isEmpty() || harness == "claude-code") modelChoices(account) else emptyList(), account, why)

    /** The model a session under a token starts on when none is picked (ADR-0079); empty
     *  for Claude Code's own default. */
    fun setClaudeTokenModel(name: String, model: String) = withHub { h ->
        h.setClaudeTokenModel(name, model).let { t -> claudeTokens.upsert(t) { it.name == t.name } }
    }

    /** The token a node's spawned sessions run under when none is picked; empty for its own
     *  login. The node's change comes back through the watch. */
    fun setDefaultClaudeToken(nodeId: String, name: String) = withHub {
        it.setDefaultClaudeToken(nodeId, name)
        say(if (name.isEmpty()) "New sessions use the machine's own login" else "New sessions use the account $name")
    }

    fun say(text: String) {
        notices.trySend(text)
    }

    /** A command's outcome: the node's note when it has one, else a short confirmation. */
    fun done(note: String, fallback: String) = say(note.ifEmpty { fallback })

    /** A command's outcome shown only when the node said something about it. */
    fun noted(note: String) {
        if (note.isNotEmpty()) say(note)
    }

    /** By what id and when a start went of which nobody said what came of it. */
    private val unanswered = HashMap<String, Pair<String, Long>>()

    /** Makes a [call] that starts a session, once: asked for again as it was within ten minutes of one that nobody answered, it
     *  goes by the same id, and the hub answers with the session that the first began. */
    suspend fun <T> once(what: String, call: suspend (id: String) -> T): T {
        val now = System.currentTimeMillis()
        unanswered.values.removeAll { now - it.second > 600_000 }
        val id = unanswered.getOrPut(what) { java.util.UUID.randomUUID().toString() to now }.first
        try {
            return call(id).also { unanswered.remove(what) }
        } catch (e: CoreException) {
            if (e !is CoreException.Unsure) unanswered.remove(what)
            throw e
        }
    }

    /** A call to the hub, what went wrong said; [taken] tells whether it went through. */
    fun withHub(taken: (Boolean) -> Unit = {}, block: suspend (Hub) -> Unit) {
        scope.launch {
            val h = hub
            if (h == null && demo != null) {
                say("This is the demo: add a hub in Settings to act on real sessions")
                taken(false)
                return@launch
            }
            if (h == null) {
                if (link == Link.Connected) say("Not connected")
                taken(false)
                return@launch
            }
            try {
                block(h)
                taken(true)
            } catch (e: Exception) {
                say(describe(e))
                taken(false)
            }
        }
    }

    /** As [withHub], but silent: nothing is said when there is no hub (the demo, a
     *  reconnect) or the call fails, for work done in the background as the person types,
     *  such as keeping a draft on the hub (item 7). */
    fun withHubQuietly(block: suspend (Hub) -> Unit) {
        val h = hub ?: return
        scope.launch {
            try {
                block(h)
            } catch (e: Exception) {
                // A hub without drafts, or a moment without a link: the phone's copy stands.
            }
        }
    }

    fun describe(e: Exception): String = when (e) {
        is CoreException.Connection -> "Cannot reach the hub: ${e.reason}"
        is CoreException.Unsure -> "No answer came, so it may have been done: ${e.reason}"
        is CoreException.Hub -> e.reason
        else -> e.message ?: e.toString()
    }

    fun onMain(block: () -> Unit) {
        scope.launch(Dispatchers.Main) { block() }
    }

    fun close() {
        state?.stop()
        state?.close()
        hub?.close()
    }
}

fun <T> MutableList<T>.replaceAll(items: List<T>) {
    clear()
    addAll(items)
}

fun <T> MutableList<T>.upsert(item: T, same: (T) -> Boolean) {
    val i = indexOfFirst(same)
    if (i >= 0) this[i] = item else add(item)
}

/** The name of the app a node is embedded in; empty for a machine's. */
val NodeInfo.appName: String get() = app.removePrefix("client:")

/** Puts it there if it says something else: who reads any of a snapshot map is told of every write to it. */
fun <K, V> MutableMap<K, V>.keep(key: K, value: V) { if (this[key] != value) this[key] = value }
