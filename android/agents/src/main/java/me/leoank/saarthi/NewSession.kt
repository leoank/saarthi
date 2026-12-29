package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.runsUnder
import uniffi.saarthi_core.ModelList
import uniffi.saarthi_core.HarnessInfo
import uniffi.saarthi_core.ModelInUse
import uniffi.saarthi_core.harnessNote
import uniffi.saarthi_core.harnessWord
import uniffi.saarthi_core.agentsOffered
import kotlinx.coroutines.delay
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.QuotaState
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.otherAccount
import uniffi.saarthi_core.needsSandbox
import uniffi.saarthi_core.profileFor
import uniffi.saarthi_core.profilesOffered
import uniffi.saarthi_core.quotaState
import uniffi.saarthi_core.shortPath
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.tightestQuota
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.rememberUpdatedState

/** Where and how a session will be started (ADR-0034): a node that allows spawning, a directory
 *  under one of its roots, made if it is missing, and its options. Kept while its sheet is closed. Without a [prompt] of its own, what
 *  stands there is the person's draft. */
class NewSessionChoice(val model: AgentsModel, nodeId: String, cwd: String, prompt: String?) {
    var nodeId by mutableStateOf(nodeId)
    var cwd by mutableStateOf(cwd)
    var create by mutableStateOf(true)
    /** Claude Code's `--permission-mode`, whose word for asking is `manual`; empty for none named: the
     *  machine's own setting, or *auto* under an account of the hub, which cannot read its own. */
    var mode by mutableStateOf("")
    /** The agent, by its harness's name; empty for the machine's first. */
    var harness by mutableStateOf("")
    /** A model's alias or name; empty for the account's. */
    var llm by mutableStateOf("")
    /** The launch profile (ADR-0038); empty for the node's own user. */
    var profile by mutableStateOf("")
    /** The Claude account (ADR-0039): null for the node's default, or as a fork's session ran; empty for the node's own login. */
    var token by mutableStateOf<String?>(null)
    /** What it belongs to; null for what its folder says. */
    var project by mutableStateOf<String?>(null)
    private val drafted = prompt == null
    private var written by mutableStateOf(prompt.orEmpty().let { TextFieldValue(it, TextRange(it.length)) })

    /** A draft has one holder, the model: here is only where the cursor stands in it. The two each had the words once, and what was typed
     *  while one was written into the other was lost. */
    var prompt: TextFieldValue
        get() = if (!drafted) written else model.draft("", "").text.let { if (it == written.text) written else TextFieldValue(it, TextRange(it.length)) }
        set(to) {
            written = to
            if (drafted && model.draft("", "").text != to.text) model.type("", "", to.text)
        }

    /** On its way to the machine: what was written stays until it is taken. */
    var starting by mutableStateOf(false)

    /** Another agent: what was picked of the one before may be nothing to it. */
    fun pick(agent: String) {
        if (agent == harness) return
        harness = agent
        mode = ""
        llm = ""
        profile = ""
        token = null
    }

    /** Once it is started with [said]: what was chosen for it alone does not reach the next one. */
    fun started(said: String) {
        if (prompt.text == said) prompt = TextFieldValue("")
        mode = ""
        llm = ""
        profile = ""
        token = null
        create = true
        project = null
    }

    /** Asked of the core with every session that there is: once for each state of them. */
    private val likely by derivedStateOf { model.projects.likely(this.nodeId, this.cwd).orEmpty() }

    fun projectOr(s: SessionInfo?): String = project ?: s?.let(model.projects::of)?.ifEmpty { null } ?: likely

    /** What the session that is started from this is given: its project. */
    fun labels(of: SessionInfo?): Map<String, String> = projectOr(of).let { if (it.isEmpty()) emptyMap() else mapOf(PROJECT to it) }
}

/** A new session, begun from the area over the tabs: where the last one was started from here, or on the
 *  first machine that takes one. */
@Composable
fun newSession(model: AgentsModel, spawned: (nodeId: String, sessionId: String) -> Unit): Deed {
    val conn = model.conn
    // A node embedded in an app is the app's, and not offered (phase PHS-20261126-f3e51h item 16).
    val spawnable = conn.nodes.filter { it.app.isEmpty() && it.connected && it.spawnRoots.isNotEmpty() }.let { remember(it) { it } }
    // Begun with the first machine that takes one, and kept from then on, also while none does.
    var begun by remember(conn.activeId) { mutableStateOf<NewSessionChoice?>(null) }
    if (begun == null && spawnable.isNotEmpty()) begun = run {
        val last = conn.prefs.getString("last_node", null)
        val node = spawnable.firstOrNull { it.id == last } ?: spawnable.first()
        val folder = conn.prefs.getString("last_folder", null)?.takeIf { f -> node.id == last && node.spawnRoots.any { f.startsWith(it) } }
        NewSessionChoice(model, node.id, folder ?: model.spawnDirs(node).first(), null).also { it.harness = lastAgent(conn, node.id) }
    }
    val c = begun
    val goes by rememberUpdatedState(spawned)
    if (c == null || spawnable.isEmpty()) return remember { Deed("session", Pane.NewSession, "", enabled = false, note = { Words("no machine", color = paint.textDim) }) {} }
    return remember(c, spawnable) { Deed("session", Pane.NewSession, "Begin a session", note = { On(conn.node(c.nodeId)?.name.orEmpty()) }) { r ->
        WhileShown { model.loadDraft("", "") }
        NewSessionForm(c, spawnable, r.focus) {
            conn.prefs.edit().putString("last_node", c.nodeId).putString("last_folder", c.cwd).putString("agent_${c.nodeId}", c.harness).apply()
            val node = c.nodeId
            val said = c.prompt.text
            c.starting = true
            val under = conn.node(node)?.let { profileFor(it, agentOf(c, it), c.profile) } ?: c.profile
            // Named unless it is Claude Code, which is what no name means.
            val agent = agentOf(c, conn.node(node))
            conn.spawn(node, c.cwd, said, c.llm, c.create, c.mode, under, if (agent?.ownLogin == true) "" else c.token, c.labels(null), agent?.let { if (it.isClaude()) "" else it.name } ?: c.harness, taken = { c.starting = false }) { id ->
                // Started: the draft is used up (item 7).
                model.draftTaken("", "", said)
                c.started(said)
                r.close()
                goes(node, id)
            }
        }
    } }
}

/** The agent of the last session begun on a machine from here. */
private fun lastAgent(conn: Connection, nodeId: String): String = conn.prefs.getString("agent_$nodeId", null).orEmpty()

/** The agent that the form starts, as its machine has it; one that is not there any more is the machine's first. */
private fun agentOf(c: NewSessionChoice, node: NodeInfo?): HarnessInfo? = node?.harnesses?.run { firstOrNull { it.name == c.harness } ?: firstOrNull() }

/** An account as the form's line has it: whose it is too, when that is somebody else. */
@Composable
private fun whose(conn: Connection, account: String): String = conn.claudeTokens.firstOrNull { it.name == account }.let {
    if (account.isEmpty()) "own login" else if (it == null || it.yours || it.person.isEmpty() || enlarged) account else "$account, ${it.person}'s"
}

private enum class Choosing { Machine, Agent, Folder, Project, Account, Profile, Mode, Model }

/** What a new session is begun with (docs/design, *A new session*): the machine, folder and account,
 *  each in the form of what can be changed, then the prompt with its line, and under it what it may
 *  do and what thinks. With [forkOf] it is a session's copy, which may go to another node (ADR-0087). */
@Composable
fun ColumnScope.NewSessionForm(c: NewSessionChoice, nodes: List<NodeInfo>, focus: FocusRequester, forkOf: SessionInfo? = null, start: () -> Unit) {
    val model = c.model
    val conn = model.conn
    val p = paint
    // The one that was chosen, or none: another in its place would be shown and not be where it starts.
    val here = nodes.firstOrNull { it.id == c.nodeId }
    val name = conn.node(c.nodeId)?.name
    val node = here ?: conn.node(c.nodeId) ?: nodes.first()
    val cannot = cannotStart(here?.id, name, c.cwd)
    // A fork goes on with the agent that it was made with, and under its profile.
    val agent = if (forkOf != null) node.harnesses.firstOrNull { it.name == forkOf.harness } else agentOf(c, node)
    // The core is asked again only where it would say something else.
    val profiles = remember(node, agent) { if (forkOf != null) emptyList() else profilesOffered(node, agent) }
    val profile = remember(node, agent, c.profile) { if (forkOf != null) null else profileFor(node, agent, c.profile).let { picked -> node.profiles.firstOrNull { it.name == picked } } }
    val unboxed = remember(node, agent, profile) { if (forkOf != null) "" else needsSandbox(node, agent, profile?.name.orEmpty()) }
    val accounts = conn.claudeTokens.filter { runsUnder(it, agent?.name.orEmpty()) }
    val itsOwn = agent?.ownLogin == true || accounts.isEmpty() && !agent.isClaude()
    // What its sessions run under there when nothing is picked.
    val usual = forkOf?.claudeToken ?: agent?.account.orEmpty().ifEmpty { if (agent.isClaude()) node.defaultClaudeToken else "" }
    val account = if (itsOwn) "" else c.token ?: usual
    val mode = if (c.mode == "manual") "default" else c.mode.ifEmpty { if (itsOwn) "default" else if (account.isNotEmpty()) "auto" else "as set there" }
    var choosing by remember { mutableStateOf<Choosing?>(null) }
    var trusting by remember { mutableStateOf(false) }
    // A fork goes on under its session's account, and what is picked here is asked for by it.
    val under = if (itsOwn) "" else c.token ?: forkOf?.claudeToken
    WhileShown(node.id, agent?.name, under) { conn.loadStartModels(node.id, agent?.name.orEmpty(), under) }
    val llms = conn.startModels(node.id, agent?.name.orEmpty(), under)
    // Its quota is by what it will belong to and by this phone; the hub decides when it is begun.
    val labels = forkOf?.labels.orEmpty() + c.labels(forkOf)
    val quotas = conn.quotas.toList()
    val quota = remember(quotas, account, labels, conn.you) { if (account.isEmpty()) null else tightestQuota(quotas, account, labels, conn.you) }
    val tokens = conn.claudeTokens.toList()
    val other = remember(tokens, quotas, account, labels, conn.you) { otherAccount(tokens, quotas, account, labels, conn.you) }
    val spent = quota != null && quotaState(quota) == QuotaState.SPENT
    WhileShown(account) { while (true) { conn.loadQuotas(); delay(30_000) } }
    val scroll = rememberScrollState()
    Column(Modifier.weight(1f, fill = false).verticalScroll(scroll)) {
        Pick("machine", "machine", if (here != null) node.name else cannot.orEmpty(), seal = name) { choosing = Choosing.Machine }
        val agents = remember(node) { if (forkOf == null) agentsOffered(node) else emptyList() }
        if (agents.size > 1) Pick("tool", "agent", harnessWord(agent?.name.orEmpty())) { choosing = Choosing.Agent }
        else if (agents.isNotEmpty()) Stands("tool", "agent", harnessWord(agents.first().name))
        Pick("folder", "folder", shortPath(c.cwd).let { if (it.length <= 20) it else "…/" + it.trimEnd('/').substringAfterLast('/') }) { choosing = Choosing.Folder }
        val place = FolderAt(node.id, c.cwd, agent?.name.orEmpty())
        WhileShown(place, node.connected) { delay(300); model.lookAt(place) }
        FolderStands(model, place) { trusting = true }
        if (trusting) TrustSheet(model, place, profile?.name?.takeIf { profile.sandboxed }.orEmpty()) { trusting = false }
        Pick("project", "project", c.projectOr(forkOf).ifEmpty { "none yet" }) { choosing = Choosing.Project }
        if (itsOwn) Stands("account", "account", if (enlarged) "own login" else "${node.name}'s own login")
        else if (accounts.isNotEmpty()) Pick("account", "account", whose(conn, account), seal = account.ifEmpty { null }, kind = SealKind.Account) { choosing = Choosing.Account }
        if (quota != null) QuotaOfNew(conn, quota, other) { c.token = it }
        if (profiles.isNotEmpty()) Pick("key", "runs as", profile?.name ?: if (unboxed.isEmpty()) "the machine's user" else "pick a sandbox") { choosing = Choosing.Profile }
        val note = if (forkOf == null && unboxed.isEmpty()) harnessNote(agent?.name.orEmpty(), if (mode == "default") "" else mode) else ""
        if (unboxed.isNotEmpty()) Lines(hang = true, foot = 9.dp) { Line(Modifier.step(20.dp)) { Words(unboxed, color = p.attention, lines = 4) } }
        if (note.isNotEmpty()) Lines(hang = true, foot = 9.dp) { Line(Modifier.step(20.dp)) { Words(note, color = p.textSoft, lines = 5) } }
        if (c.mode == "bypassPermissions") Lines(hang = true) { Line(Modifier.step(24.dp)) { Words("Every tool runs without asking.", color = p.bad, lines = 2) } }
        if (profile?.sandboxed == true && agent?.onlyBoxed != true) Lines(hang = true) { Line(Modifier.step(24.dp)) { Words("In the ${profile.name} sandbox it cannot ask questions.", color = p.textDim, lines = 2) } }
        if (forkOf != null) Lines(hang = true) { Line(Modifier.step(24.dp)) { Words("The conversation comes with it, its paths moved there. Say what else differs.", color = p.textDim, lines = 3) } }
        Piece { Headline(Pane.Prompt, Modifier.padding(top = 27.dp)) }
        Piece { Lines(foot = 32.dp) {
            Line(Modifier.step(35.dp), sign = { GlyphSign("prompt", p.text) }) { Writing(c.prompt, { c.prompt = it }, if (forkOf != null) "and then?" else "what should it do?", Modifier.focusRequester(focus).staysIn(scroll)) }
        } }
    }
    // The shell's own swipes are the tabs' line's here.
    Piece { CompositionLocalProvider(LocalFoot provides Modifier) {
        val llm = llms.choices.firstOrNull { it.value == c.llm }
        Controls(
            // A fork goes on as its session ran.
            if (forkOf == null) mode else modeOf(forkOf).ifEmpty { "as it ran" }, if (forkOf == null) ({ choosing = Choosing.Mode }) else null, c.mode.isNotEmpty(),
            // The one it takes when none is picked has its name here too.
            (if (c.llm.isEmpty()) usualModel(llms) else llm?.label?.removeSuffix(LATEST) ?: c.llm)?.let { ModelInUse(it.substringAfterLast('/'), "") }, { choosing = Choosing.Model }, c.llm.isNotEmpty(),
        )
    } }
    // Without a prompt the session waits for its first message.
    Piece { Ends(if (forkOf != null) "fork it" else "start it", cannot ?: if (unboxed.isNotEmpty()) "not without a sandbox" else if (spent) "its quota is used up" else ("on ${node.name}" + if (c.prompt.text.isBlank() && forkOf == null && !enlarged) ", to wait" else ""), works = c.starting, enabled = cannot == null && unboxed.isEmpty() && !spent, onClick = start) }
    val done = { choosing = null }
    when (choosing) {
        Choosing.Machine -> ChoiceSheet(Pane.Machines, "on which machine", nodes.sortedBy { it.name }.map { Triple(it.id, it.name, "") }, node.id, done) { id ->
            if (id != c.nodeId) {
                val to = nodes.first { it.id == id }
                c.nodeId = id
                c.profile = ""
                c.token = null
                if (forkOf == null) c.pick(lastAgent(conn, id))
                c.cwd = forkOf?.let { folderOf(it, to) } ?: model.spawnDirs(to).firstOrNull().orEmpty()
            }
        }
        Choosing.Agent -> ChoiceSheet(
            Pane.RunsWith, "which agent",
            agentsOffered(node).map { Triple(it.name, harnessWord(it.name), if (it.ownLogin || !it.isClaude() && conn.claudeTokens.none { t -> runsUnder(t, it.name) }) "On ${node.name}'s own login. No account of the hub's fits it yet." else "On an account of the hub's, or ${node.name}'s own login.") },
            agent?.name.orEmpty(), done,
        ) { c.pick(it) }
        Choosing.Project -> ProjectSheet(model.projects, c.projectOr(forkOf), model.projects.choices(c.nodeId, c.cwd), "What the session belongs to: history and usage are kept by it.", done) { c.project = it }
        Choosing.Folder -> FolderSheet(c, node, model.spawnDirs(node), done)
        Choosing.Account -> ChoiceSheet(
            Pane.Accounts, "account",
            // Of the node's default and its own login only one shows where they are the same.
            listOf(Triple("\u0000", usual.ifEmpty { "own login" }, if (forkOf != null) "as it ran" else "${node.name}'s default")) +
                accounts.filter { it.name != usual }.map { Triple(it.name, it.name, if (it.yours || it.person.isEmpty()) "" else "${it.person}'s") } +
                if (usual.isEmpty()) emptyList() else listOf(Triple("", "own login", "${harnessWord(agent?.name.orEmpty()).replaceFirstChar { it.uppercase() }}'s login on ${node.name}")),
            c.token ?: "\u0000", done,
        ) { c.token = if (it == "\u0000") null else it }
        Choosing.Profile -> ChoiceSheet(Pane.RunsWith, "runs as", (if (agent?.onlyBoxed == true) emptyList() else listOf(Triple("", "the machine's user", ""))) + profiles.map { Triple(it.name, it.name, listOf(it.description, it.reaches).filter(String::isNotEmpty).joinToString(", ")) }, profile?.name.orEmpty(), done) { c.profile = it }
        Choosing.Mode -> ModeSheet(mode, { m -> agent == null || agent.modes.isEmpty() || m in agent.modes }, dismiss = done) { c.mode = if (it == "default") "manual" else it }
        Choosing.Model -> ModelSheet((llms.choices.firstOrNull { it.value == c.llm }?.label ?: c.llm).takeIf { c.llm.isNotEmpty() }?.let { ModelInUse(it, "") }, llms, null, start = true, dismiss = done) { m, _ -> done(); c.llm = m }
        null -> Unit
    }
}

/** A fork goes to its own directory on its own node, else to one of the same name under the other's first root. */
internal fun folderOf(s: SessionInfo, to: NodeInfo): String? =
    if (s.nodeId == to.id) s.cwd else to.spawnRoots.firstOrNull()?.trimEnd('/')?.let { "$it/${s.cwd.trimEnd('/').substringAfterLast('/')}" }

/** Where on the machine: a folder it knows, or one written here, made if it is missing. */
@Composable
private fun FolderSheet(c: NewSessionChoice, node: NodeInfo, known: List<String>, dismiss: () -> Unit) = Sheet(dismiss) {
    val p = paint
    var written by remember { mutableStateOf(TextFieldValue(c.cwd, TextRange(c.cwd.length))) }
    Column(Modifier.imePadding()) {
        Lines(foot = 11.dp) { Line(Modifier.step(34.dp), sign = { GlyphSign("folder", p.text) }) { Words("in which folder", strong = true) } }
        // The line to write another one on stays in view under a long list.
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            for (d in known) OneOf(d.trimEnd('/').substringAfterLast('/'), shortPath(d), d == c.cwd) { dismiss(); c.cwd = d }
        }
        Hairline(Modifier.padding(top = 12.dp))
        Lines(foot = 11.dp, hang = true) {
            ButtonLine(Modifier.step(33.dp), sign = { GlyphSign("prompt", p.text) }, buttons = {
                GlyphButton("enter", "Take this folder", p.text, enabled = written.text.isNotBlank()) { dismiss(); c.cwd = written.text.trim() }
            }) { Writing(written, { written = it.copy(text = it.text.replace("\n", "")) }, "another folder", waits = false) }
            Line(Modifier.step(24.dp)) { Words("under ${node.spawnRoots.joinToString(" or ") { shownName(shortPath(it)) }}", color = p.textDim, lines = 3) }
        }
        Act("made if it is missing", if (c.create) "yes" else "no") { c.create = !c.create }
        Spacer(Modifier.height(16.dp))
    }
}

private fun HarnessInfo?.isClaude() = this == null || name.isEmpty() || name == "claude-code"

/** The model that a start takes when none is picked, where the hub knows it: "Opus 5.7" of its default line, "lmstudio/google/gemma-4-e4b"
 *  of *Pi's own: lmstudio/google/gemma-4-e4b*. */
internal fun usualModel(l: ModelList): String? = l.choices.firstOrNull()?.detail?.substringAfter(": ")?.takeIf { it.isNotEmpty() && !it.endsWith("'s own") }

/** A session's fork, in a sheet of its own. */
@Composable
fun ForkSheet(model: AgentsModel, s: SessionInfo, nodes: List<NodeInfo>, dismiss: () -> Unit, start: (NewSessionChoice) -> Unit) = Sheet(dismiss) {
    val c = remember(s.id) {
        val to = nodes.firstOrNull { it.id == s.nodeId } ?: nodes.first()
        NewSessionChoice(model, to.id, folderOf(s, to).orEmpty(), "")
    }
    Column(Modifier.imePadding()) {
        Box(Modifier.padding(top = 1.dp)) {
            Lines(foot = 11.dp) { Line(Modifier.step(33.dp), sign = { GlyphSign("fork", paint.text) }) { Words("fork “${s.title()}”", strong = true, lines = 2) } }
        }
        NewSessionForm(c, nodes, remember { FocusRequester() }, forkOf = s) { start(c) }
    }
}
