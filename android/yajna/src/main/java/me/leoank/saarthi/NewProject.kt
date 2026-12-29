package me.leoank.saarthi

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.runsUnder
import uniffi.saarthi_core.NotebookInfo
import uniffi.saarthi_core.shortPath

/** The yajna commands that start a project, by the kind of project (yajna's plugin). */
private val projectKinds = listOf(
    Triple("project", "general", "A question to study, with its first experiments"),
    Triple("code-project", "software", "Code with its design, decisions and first spikes"),
    Triple("bio-project", "wet lab", "System, readouts, protocols, materials and safety"),
    Triple("ml-project", "machine learning", "Data, baseline, metric and the sweep plan"),
    Triple("hardware-project", "hardware", "A build: parts, design sources and characterization"),
)

/** A project to be begun, kept while its sheet is closed. */
class NewProject(val model: YajnaModel, val spawned: (nodeId: String, sessionId: String) -> Unit) {
    var book by mutableStateOf("")
    var kind by mutableStateOf(projectKinds.first().first)
    var brief by mutableStateOf(TextFieldValue(""))
    var llm by mutableStateOf("")
    private var starting by mutableStateOf(false)
    /** Null for the machine's default. */
    var token by mutableStateOf<String?>(null)

    /** A new project in a lab notebook (ADR-0053, 0060): a session spawned in the notebook on
     *  `/yajna:<kind> <brief>`, which reads the notebook and then interviews the person. [here] is the
     *  notebook that is looked at, by its machine and path, where one is. */
    @Composable
    fun deed(here: Pair<String, String>? = null): Deed {
        val labs = model.projectNotebooks()
        val lab = here?.let { (node, url) -> labs.firstOrNull { it.nodeId == node && it.url == url } } ?: labs.firstOrNull { it.key() == book } ?: labs.firstOrNull()
        return remember(labs, lab, here) { Deed(
            "project", Pane.NewProject, "Begin a project", deep = if (here != null) 1 else 0, enabled = lab != null,
            note = { if (lab == null || !LocalNarrow.current) Words(lab?.namespace ?: "no lab", color = paint.textDim) },
        ) { r -> if (lab != null) Form(labs, lab, r) } }
    }

    private enum class Choosing { Book, Kind, Account, Model }

    @Composable
    private fun ColumnScope.Form(labs: List<NotebookInfo>, lab: NotebookInfo, r: Rising) {
        val conn = model.conn
        val p = paint
        val node = conn.node(lab.nodeId)
        val account = token ?: node?.defaultClaudeToken.orEmpty()
        var choosing by remember { mutableStateOf<Choosing?>(null) }
        WhileShown(lab.nodeId, token) { conn.loadStartModels(lab.nodeId, "", token) }
        val llms = conn.startModels(lab.nodeId, "", token).choices
        val accounts = conn.claudeTokens.filter { runsUnder(it, "") }
        val scroll = rememberScrollState()
        Column(Modifier.weight(1f, fill = false).verticalScroll(scroll)) {
            Pick("machine", "notebook", lab.namespace, seal = node?.name) { choosing = Choosing.Book }
            Pick("folder", "kind", projectKinds.first { it.first == kind }.second) { choosing = Choosing.Kind }
            if (accounts.isNotEmpty()) Pick("account", "account", account.ifEmpty { "own login" }, seal = account.ifEmpty { null }, kind = SealKind.Account) { choosing = Choosing.Account }
            Pick("model", "model", (llms.firstOrNull { it.value == llm }?.label ?: llm).lowercase().ifEmpty { "the account's" }) { choosing = Choosing.Model }
            Piece { Headline(Pane.Prompt, Modifier.padding(top = 27.dp)) }
            Piece { Lines(foot = 11.dp, hang = true) {
                Line(Modifier.step(35.dp), sign = { GlyphSign("prompt", p.text) }) { Writing(brief, { brief = it }, "what is it about?", Modifier.focusRequester(r.focus).staysIn(scroll)) }
                Line(Modifier.step(32.dp)) { Words("Claude reads the notebook, then asks you one thing at a time. Nothing is made until you agree.", color = p.textDim, lines = 4) }
            } }
        }
        Piece { Ends("start the interview", if (LocalNarrow.current) "" else "on ${node?.name.orEmpty()}", works = starting, enabled = brief.text.isNotBlank()) {
            // One line: the command takes the rest of the line as its brief.
            val text = brief.text.trim().replace(Regex("\\s+"), " ")
            val said = brief.text
            starting = true
            conn.spawn(lab.nodeId, lab.path, "/yajna:$kind $text", llm, false, "", "", token, taken = { starting = false }) { id ->
                // Taken: what was written has done its work.
                if (brief.text == said) brief = TextFieldValue("")
                r.close()
                spawned(lab.nodeId, id)
            }
        } }
        val done = { choosing = null }
        when (choosing) {
            Choosing.Book -> ChoiceSheet(Pane.Notebooks, "in which notebook", labs.map { Triple(it.key(), it.namespace, "on ${conn.node(it.nodeId)?.name}, ${shortPath(it.path)}") }, lab.key(), done) { book = it; token = null }
            Choosing.Kind -> ChoiceSheet(Pane.NewProject, "what kind", projectKinds, kind, done) { kind = it }
            Choosing.Account -> ChoiceSheet(
                Pane.Accounts, "account",
                listOf(Triple("\u0000", node?.defaultClaudeToken.orEmpty().ifEmpty { "own login" }, "${node?.name}'s default")) + accounts.filter { it.name != node?.defaultClaudeToken }.map { Triple(it.name, it.name, "") },
                token ?: "\u0000", done,
            ) { token = if (it == "\u0000") null else it }
            Choosing.Model -> ChoiceSheet(Pane.Model, "model", llms.map { Triple(it.value, it.label, it.detail) }, llm, done) { llm = it }
            null -> Unit
        }
    }
}

private fun NotebookInfo.key() = "$nodeId/$namespace"
