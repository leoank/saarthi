package me.leoank.saarthi

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import uniffi.saarthi_core.ProjectChoice
import uniffi.saarthi_core.SessionFilter
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.historyPage
import uniffi.saarthi_core.likelyProject
import uniffi.saarthi_core.projectChoices
import uniffi.saarthi_core.projectOf

/** The label that says what a session's work belongs to (ADR-0088). */
const val PROJECT = "project"

/** What the hub knows of projects: every session should belong to one, and one that does not is asked
 *  for it. A project is a label like any other, so a rule, another client or a model may give it too, and
 *  any of them can change it. */
class Projects(private val conn: Connection) {
    /** Every project with how many sessions it has over all time, the largest first, kept for the next start. */
    var known by mutableStateOf(runCatching { JSONObject(conn.prefs.getString("projects", "{}")!!) }.getOrDefault(JSONObject()).let { o -> o.keys().asSequence().associateWith { o.getInt(it) } })
        private set
    /** Given here and not yet back from the hub with the session, by `node/session`. */
    private val given = mutableStateMapOf<String, Given>()
    /** Earlier sessions this phone was told of, by which a folder's project is known. */
    private val past = mutableStateMapOf<String, SessionInfo>()

    fun load() = conn.withHubQuietly { h ->
        known = h.labelValues(PROJECT).sortedByDescending { it.sessions }.associate { it.value to it.sessions.toInt() }
        conn.prefs.edit().putString("projects", JSONObject(known).toString()).apply()
        if (past.isEmpty()) saw(h.history("", "", historyPage(), SessionFilter("", emptyMap())).items.map { it.session })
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

    /** Gives sessions a project, or takes it off with an empty [name]; shown at once. The hub gives it to all of them or to
     *  none: [done] is told which have none of it. */
    fun give(sessions: List<Pair<String, String>>, name: String, done: (failed: List<Pair<String, String>>) -> Unit = {}) = conn.withHub({ if (!it) done(sessions) }) { h ->
        val all = (past + conn.sessions.associateBy { "${it.nodeId}/${it.id}" })
        for ((node, id) in sessions) given["$node/$id"] = Given(all["$node/$id"]?.let(::projectOf).orEmpty(), name)
        try {
            h.setLabels(sessions.map { it.second }, if (name.isEmpty()) emptyMap() else mapOf(PROJECT to name), if (name.isEmpty()) listOf(PROJECT) else emptyList())
        } catch (e: Exception) {
            for ((node, id) in sessions) given.remove("$node/$id")
            throw e
        }
        if (name.isNotEmpty() && name !in known) known = known + (name to sessions.size)
        load()
        done(emptyList())
    }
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
        if (written.text.isNotBlank()) Ends("take this name") { take(written.text.trim()) }
    }
}
