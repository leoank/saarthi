package me.leoank.saarthi

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.saarthi_core.HistoryItem
import uniffi.saarthi_core.SessionFilter
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.historyBefore
import uniffi.saarthi_core.historyHasMore
import uniffi.saarthi_core.historyPage
import uniffi.saarthi_core.sessionRepo

/** The label that says what a session's work belongs to (ADR-0088). */
const val PROJECT = "project"

/** The project a session is filed under; empty for none. This and the two after it are main's
 *  `saarthi_core::projects`, by name and rule: where the core has them they go, and its own are
 *  imported. */
fun projectOf(session: SessionInfo): String = session.labels[PROJECT].orEmpty()

/** A project to pick for a folder; [new]: no session is filed under it yet, and it is the folder's own name. */
data class ProjectChoice(val name: String, val new: Boolean)

/** The project a session in [cwd] on [nodeId] is likely of: that of the last session in the same folder
 *  there, else in the folder of that path on another machine, else in the same repository. */
fun likelyProject(nodeId: String, cwd: String, gitBranch: String, sessions: List<SessionInfo>): String? {
    val here = cwd.trimEnd('/')
    val path = short(here)
    val repo = sessionRepo(here, gitBranch)
    fun near(s: SessionInfo): Int {
        val c = s.cwd.trimEnd('/')
        return when {
            c == here && s.nodeId == nodeId -> 3
            short(c) == path -> 2
            repo.isNotEmpty() && sessionRepo(c, s.gitBranch) == repo -> 1
            else -> 0
        }
    }
    return sessions.filter { projectOf(it).isNotEmpty() }.map { near(it) to it }.filter { it.first > 0 }
        .maxWithOrNull(compareBy({ it.first }, { it.second.startedMs }))?.let { projectOf(it.second) }
}

/** The projects to pick from for a session in [cwd] on [nodeId]: the likely one first, or where none is,
 *  one called as the repository; then those of [sessions], the last used first; then the rest of [known],
 *  the keys of the hub's statistics by `label:project`. */
fun projectChoices(nodeId: String, cwd: String, gitBranch: String, sessions: List<SessionInfo>, known: List<String>): List<ProjectChoice> {
    val there = (sessions.sortedByDescending { it.startedMs }.map(::projectOf) + known.sorted()).filter { it.isNotEmpty() }
    val first = likelyProject(nodeId, cwd, gitBranch, sessions) ?: sessionRepo(cwd, gitBranch)
    return (listOf(first).filter { it.isNotEmpty() }.map { ProjectChoice(it, it !in there) } + there.map { ProjectChoice(it, false) }).distinctBy { it.name }
}

/** What the hub knows of projects: every session should belong to one, and one that does not is asked
 *  for it. A project is a label like any other, so a rule, another client or a model may give it too, and
 *  any of them can change it. */
class Projects(private val conn: Connection) {
    /** What is open in history, by the project's name, empty for those without one, and where one is in
     *  it: kept, so that back from a session it is as it was. */
    val open = mutableStateMapOf<String, ProjectPast>()
    var filter: Any? = null
    val list = LazyListState()

    /** Every project with how many sessions it has over all time, the largest first: from the hub's
     *  statistics, kept for the next start. */
    var known by mutableStateOf(runCatching { JSONObject(conn.prefs.getString("projects", "{}")!!) }.getOrDefault(JSONObject()).let { o -> o.keys().asSequence().associateWith { o.getInt(it) } })
        private set
    /** How many sessions have none; null while the hub has not said. */
    var without by mutableStateOf<Int?>(null)
        private set
    /** Given here and not yet back from the hub with the session, by `node/session`. */
    private val given = mutableStateMapOf<String, Given>()
    /** Earlier sessions this phone was told of, by which a folder's project is known. */
    private val past = mutableStateMapOf<String, SessionInfo>()

    fun load() = conn.withHubQuietly { h ->
        val groups = h.stats(0L, "label:$PROJECT", emptyMap()).groups
        known = groups.filter { it.key.isNotEmpty() }.sortedByDescending { it.sessions }.associate { it.key to it.sessions.toInt() }
        without = groups.firstOrNull { it.key.isEmpty() }?.sessions?.toInt() ?: 0
        conn.prefs.edit().putString("projects", JSONObject(known).toString()).apply()
        if (past.isEmpty()) saw(h.history("", 0L, historyPage(), SessionFilter("", emptyMap())).map { it.session })
    }

    fun saw(sessions: List<SessionInfo>) {
        for (s in sessions) past["${s.nodeId}/${s.id}"] = s
        heard(sessions)
    }

    /** What the hub says of a session's project stands over what was given here, once it says anything. */
    private fun heard(sessions: List<SessionInfo>) {
        for (s in sessions) if (given["${s.nodeId}/${s.id}"]?.done(projectOf(s)) == true) given.remove("${s.nodeId}/${s.id}")
    }

    init { conn.scope.launch { snapshotFlow { conn.sessions.toList() }.collect(::heard) } }

    /** Every session known here, with the project it was just given. */
    private fun sessions(): List<SessionInfo> = (past + conn.sessions.associateBy { "${it.nodeId}/${it.id}" }).map { (k, s) ->
        given[k]?.over(projectOf(s))?.let { s.copy(labels = if (it.isEmpty()) s.labels - PROJECT else s.labels + (PROJECT to it)) } ?: s
    }

    fun of(s: SessionInfo): String = projectOf(s).let { given["${s.nodeId}/${s.id}"]?.over(it) ?: it }

    /** The names there are: the hub's, and those of live sessions it has not counted yet. */
    fun names(): List<String> = (known.keys + conn.sessions.map(::of).filter { it.isNotEmpty() }).distinct()

    fun likely(nodeId: String, cwd: String, gitBranch: String = ""): String? = likelyProject(nodeId, cwd, gitBranch, sessions())

    fun choices(nodeId: String, cwd: String, gitBranch: String = ""): List<ProjectChoice> = projectChoices(nodeId, cwd, gitBranch, sessions(), names())

    /** Gives sessions a project, or takes it off with an empty [name]; shown at once. One that fails holds
     *  up no other: [done] is told which did. */
    fun give(sessions: List<Pair<String, String>>, name: String, done: (failed: List<Pair<String, String>>) -> Unit = {}) = conn.withHub({ if (!it) done(sessions) }) { h ->
        val all = (past + conn.sessions.associateBy { "${it.nodeId}/${it.id}" })
        for ((node, id) in sessions) given["$node/$id"] = Given(all["$node/$id"]?.let(::projectOf).orEmpty(), name)
        val (failed, why) = each(sessions) { (node, id) -> h.setLabels(node, id, if (name.isEmpty()) emptyMap() else mapOf(PROJECT to name), if (name.isEmpty()) listOf(PROJECT) else emptyList()) }
        for ((node, id) in failed) given.remove("$node/$id")
        if (why != null) conn.say((if (failed.size == sessions.size) "Not given: " else "${failed.size} of ${sessions.size} not given: ") + conn.describe(why))
        if (name.isNotEmpty() && name !in known && failed.size < sessions.size) known = known + (name to sessions.size - failed.size)
        load()
        done(failed)
    }
}

/** A project's earlier sessions, a page at a time as the hub gives them by its label, so that a
 *  project is whole whatever else is loaded. With an empty [name], those without one, which no hub
 *  can be asked for yet: every session a page at a time, and of those the ones that have none. What an app
 *  began is in none of them: with [app] it is that, by the app's name. */
class ProjectPast(private val model: AgentsModel, val name: String, private val app: Boolean = false) {
    private val loaded = mutableStateListOf<HistoryItem>()
    var loading by mutableStateOf(false)
        private set
    var more by mutableStateOf(true)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    /** How many sessions were looked at. */
    val seen: Int get() = loaded.size
    val items: List<HistoryItem> get() = loaded.filter { model.conn.appOf(it.session).let { of -> if (app) of == name else of.isEmpty() && model.projects.of(it.session) == name } }

    fun load(older: Boolean = false) = model.conn.withHub { h ->
        if (loading || older && !more) return@withHub
        loading = true
        try {
            val f = model.filter
            val labels = f.labels + if (name.isEmpty() || app) emptyMap() else mapOf(PROJECT to name)
            val page = h.history(f.nodeId, historyBefore(loaded, older), historyPage(), SessionFilter(if (app) "client:$name" else model.launchedBy(), labels))
            if (!older) loaded.clear()
            loaded.addAll(page)
            model.history.addAll(page.filter { h -> model.history.none { it.session.nodeId == h.session.nodeId && it.session.id == h.session.id } })
            more = historyHasMore(page.size.toUInt())
            error = null
            model.projects.saw(page.map { it.session })
        } catch (e: Exception) {
            error = model.conn.describe(e)
        } finally {
            loading = false
        }
    }

    fun drop(s: SessionInfo) = loaded.removeAll { it.session.nodeId == s.nodeId && it.session.id == s.id }
}

/** Asks which project: the likely one first, or a new one called as the folder, then those there are, then
 *  one to write. */
@Composable
fun ProjectSheet(projects: Projects, now: String, choices: List<ProjectChoice>, what: String, dismiss: () -> Unit, pick: (String) -> Unit) = Sheet(dismiss) {
    val p = paint
    LaunchedEffect(Unit) { projects.load() }
    var written by remember { mutableStateOf(TextFieldValue("")) }
    fun take(name: String) { dismiss(); pick(name) }
    Column(Modifier.imePadding()) {
        Lines(foot = 11.dp, hang = true) {
            Line(Modifier.step(34.dp), sign = { GlyphSign("project", p.text) }) { Words("which project", strong = true) }
            Line(Modifier.step(20.dp)) { Words(what, color = p.textDim, lines = 2) }
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            for (c in choices) OneOf(c.name, if (c.new) "new, called as its folder" else "", c.name == now) { take(c.name) }
            if (now.isNotEmpty()) OneOf("none", "", false) { take("") }
        }
        Hairline(Modifier.padding(top = 8.dp))
        Lines(foot = 23.dp, hang = true) {
            Line(Modifier.step(33.dp), sign = { GlyphSign("plus", p.text) }) { Writing(written, { written = it.copy(text = it.text.replace("\n", "")) }, "a new one", waits = choices.isEmpty()) }
        }
        if (written.text.isNotBlank()) Ask("take this name", Weight.Main) { take(written.text.trim()) }
    }
}
