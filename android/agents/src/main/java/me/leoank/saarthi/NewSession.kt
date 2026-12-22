package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.UnfoldMore
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.WarningAmber
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SuggestionChip
import androidx.compose.material3.SuggestionChipDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.foundation.border
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.saarthi_core.ClaudeTokenInfo
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.SessionInfo

/** Permission modes offered: claude's `--permission-mode` values, empty for the user's
 *  default, each with a line saying what it means. */
private val modes = listOf(
    Triple("Ask", "", "Permission requests come to this app"),
    Triple("Accept edits", "acceptEdits", "File edits go ahead; other tools ask"),
    Triple("Auto", "auto", "Claude Code decides what is safe to run; the rest asks"),
    Triple("Plan", "plan", "Reads and plans; changes nothing"),
    Triple("Bypass", "bypassPermissions", "Every tool runs without asking"),
)

/** A new headless session (ADR-0034), as a full-screen sheet: the first prompt on top, then
 *  where it runs (a node that allows spawning, a directory under one of its roots, made if
 *  missing unless unticked), then its options as rows that each open a menu: model,
 *  permission mode, the Claude account when the hub holds named tokens (ADR-0039) and the
 *  launch profile when the node has any (ADR-0038). [start] gets the node's id and the
 *  choices; its token is null for the node's default, empty for the node's own login. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NewSessionDialog(
    model: AgentsModel,
    nodes: List<NodeInfo>,
    tokens: List<ClaudeTokenInfo>,
    dismiss: () -> Unit,
    /** The session this forks onto a node (ADR-0087); null for a new session. */
    forkOf: SessionInfo? = null,
    start: (nodeId: String, cwd: String, prompt: String, model: String, create: Boolean, mode: String, profile: String, token: String?) -> Unit,
) {
    var nodeId by remember { mutableStateOf(forkOf?.nodeId?.takeIf { id -> nodes.any { it.id == id } } ?: nodes.first().id) }
    val node = nodes.firstOrNull { it.id == nodeId } ?: nodes.first()
    // A fork goes to its own directory on its own node, else to one of the same name under
    // the node's first root.
    val forkDir = forkOf?.let { f ->
        if (f.nodeId == node.id) f.cwd
        else node.spawnRoots.firstOrNull()?.trimEnd('/')?.let { "$it/${f.cwd.trimEnd('/').substringAfterLast('/')}" }
    }
    val dirs = model.spawnDirs(node)
    var cwd by remember(nodeId) { mutableStateOf(forkDir ?: dirs.firstOrNull() ?: "") }
    var prompt by remember { mutableStateOf(if (forkOf == null) model.draft("", "") else "") }
    // A new session's prompt is this person's draft on the hub too (item 7); a fork's is not.
    if (forkOf == null) {
        LaunchedEffect(Unit) { model.loadDraft("", "") }
        LaunchedEffect(prompt) { model.setDraft("", "", prompt) }
        val remote = model.conn.drafts["/"]
        LaunchedEffect(remote) {
            if (remote != null && model.draftReplaces("", "", remote.text, prompt)) prompt = remote.text
        }
    }
    var chosen by remember { mutableStateOf("") }
    var create by remember { mutableStateOf(true) }
    var mode by remember { mutableStateOf("") }
    var profileName by remember(nodeId) { mutableStateOf("") }
    val profile = node.profiles.firstOrNull { it.name == profileName }
    var token by remember(nodeId) { mutableStateOf<String?>(null) }
    val effective = token ?: forkOf?.claudeToken ?: node.defaultClaudeToken
    val bypass = mode == "bypassPermissions"

    Dialog(
        onDismissRequest = dismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(if (forkOf != null) "Fork session" else "New session") },
                    navigationIcon = { IconButton(onClick = dismiss) { Icon(Icons.Filled.Close, "Cancel") } },
                )
            },
            bottomBar = {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .background(MaterialTheme.colorScheme.surface)
                        .navigationBarsPadding()
                        .imePadding()
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                ) {
                    Button(
                        enabled = cwd.isNotBlank(),
                        onClick = { start(node.id, cwd, prompt, chosen, create, mode, profile?.name ?: "", token) },
                        contentPadding = PaddingValues(vertical = 14.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            when {
                                forkOf != null -> if (prompt.isBlank()) "Fork idle" else "Fork with this prompt"
                                prompt.isBlank() -> "Start idle"
                                else -> "Start session"
                            },
                        )
                    }
                }
            },
        ) { padding ->
            Column(
                Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
            ) {
                OutlinedTextField(
                    value = prompt,
                    onValueChange = { prompt = it },
                    minLines = 4,
                    maxLines = 10,
                    placeholder = { Text(if (forkOf != null) "Tell Claude it is on another machine, and what changed" else "What should Claude work on?") },
                    supportingText = {
                        Text(
                            if (forkOf != null) "Optional. The conversation comes with its paths moved here and its project's memory; anything else that differs is yours to say."
                            else "Optional. Without it the session waits for your first message.",
                        )
                    },
                    shape = RoundedCornerShape(16.dp),
                    colors = OutlinedTextFieldDefaults.colors(
                        unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerLow,
                        focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerLow,
                        unfocusedBorderColor = MaterialTheme.colorScheme.surfaceContainerLow,
                    ),
                    modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                )

                Heading("Where")
                // A menu rather than buttons: there will be many nodes. Shown with one too,
                // so the sheet says where the session runs.
                Group(Modifier.padding(bottom = 12.dp)) {
                    Choice("Node", node.name, nodes.sortedBy { it.name }.map { it.name to it.id }, nodeId) { nodeId = it }
                }
                OutlinedTextField(
                    value = cwd,
                    onValueChange = { cwd = it },
                    singleLine = true,
                    leadingIcon = { Icon(Icons.Outlined.Folder, null) },
                    supportingText = { Text("Under ${node.spawnRoots.joinToString(" or ") { short(it) }}") },
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.fillMaxWidth(),
                )
                if (dirs.size > 1) {
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(dirs) { d ->
                            val on = d == cwd
                            SuggestionChip(
                                onClick = { cwd = d },
                                label = { Text(d.trimEnd('/').substringAfterLast('/'), maxLines = 1) },
                                colors = if (on) {
                                    SuggestionChipDefaults.suggestionChipColors(
                                        containerColor = MaterialTheme.colorScheme.secondaryContainer,
                                        labelColor = MaterialTheme.colorScheme.onSecondaryContainer,
                                    )
                                } else {
                                    SuggestionChipDefaults.suggestionChipColors()
                                },
                                border = if (on) null else SuggestionChipDefaults.suggestionChipBorder(true),
                            )
                        }
                    }
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable { create = !create },
                ) {
                    Checkbox(checked = create, onCheckedChange = { create = it })
                    Text("Create the directory if it is missing", style = MaterialTheme.typography.bodyMedium)
                }

                Heading("Options")
                Group {
                    // The account's models from the hub, newest first (ADR-0093).
                    LaunchedEffect(Unit) { model.conn.loadModels() }
                    val choices = model.conn.modelChoices(effective)
                    Choice(
                        "Model",
                        choices.firstOrNull { it.value == chosen }?.label ?: chosen.ifEmpty { "Default" },
                        choices.map { it.label to it.value },
                        chosen,
                        details = choices.associate { it.value to it.detail },
                    ) { chosen = it }
                    if (forkOf == null) Divider()
                    if (forkOf == null) Choice(
                        "Permissions",
                        modes.first { it.second == mode }.first,
                        modes.map { it.first to it.second },
                        mode,
                        details = modes.associate { it.second to it.third },
                    ) { mode = it }
                    if (tokens.isNotEmpty() && forkOf != null) {
                        Divider()
                        // As a resume: the account it last ran under unless another is picked.
                        val last = "As it ran (${forkOf.claudeToken.ifEmpty { "own login" }})"
                        Choice(
                            "Claude account",
                            when (token) {
                                null -> forkOf.claudeToken.ifEmpty { "Node's login" }
                                "" -> "Node's login"
                                else -> token!!
                            },
                            listOf(last to "\u0000") + tokens.map { it.name to it.name } + listOf("Node's own login" to ""),
                            token ?: "\u0000",
                        ) { token = if (it == "\u0000") null else it }
                    } else if (tokens.isNotEmpty()) {
                        Divider()
                        val default = "Node default (${node.defaultClaudeToken.ifEmpty { "own login" }})"
                        val options = listOf(default to "\u0000") + tokens.map { it.name to it.name } +
                            // With no default the first option already is the node's own login.
                            if (node.defaultClaudeToken.isEmpty()) emptyList() else listOf("Node's own login" to "")
                        Choice(
                            "Claude account",
                            when (token) {
                                null -> node.defaultClaudeToken.ifEmpty { "Node's login" }
                                "" -> "Node's login"
                                else -> token!!
                            },
                            options,
                            token ?: "\u0000",
                        ) { token = if (it == "\u0000") null else it }
                    }
                    if (node.profiles.isNotEmpty() && forkOf == null) {
                        Divider()
                        Choice(
                            "Runs as",
                            profile?.name ?: "This node's user",
                            listOf("This node's user" to "") + node.profiles.map { it.name to it.name },
                            profileName,
                            details = node.profiles.associate { it.name to it.description },
                        ) { profileName = it }
                    }
                }

                val sandbox = if (profile?.sandboxed == true) " in the ${profile.name} sandbox" else ""
                val login = when {
                    effective.isNotEmpty() -> "$sandbox under the $effective account".trimStart()
                    profile?.sandboxed == true -> "in the ${profile.name} sandbox, with its own Claude login"
                    else -> "with ${node.name}'s own Claude login"
                }
                if (bypass) {
                    Row(
                        verticalAlignment = Alignment.Top,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(top = 16.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(MaterialTheme.colorScheme.errorContainer)
                            .padding(12.dp),
                    ) {
                        Icon(
                            Icons.Outlined.WarningAmber,
                            null,
                            tint = MaterialTheme.colorScheme.onErrorContainer,
                            modifier = Modifier.size(20.dp),
                        )
                        Spacer(Modifier.width(10.dp))
                        Text(
                            "Runs headless $login, and every tool runs without asking, as with --dangerously-skip-permissions.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onErrorContainer,
                        )
                    }
                } else {
                    Text(
                        "Runs headless $login. Its questions and permission requests come here" + (if (profile?.sandboxed == true) "; in a sandbox it cannot ask questions." else "."),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = 12.dp, start = 4.dp, end = 4.dp),
                    )
                }
                Spacer(Modifier.height(24.dp))
            }
        }
    }
}
