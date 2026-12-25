package me.leoank.saarthi

import android.os.Build
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.ContentPaste
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.sp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.saarthi_core.coreVersion

/** The four themes (ADR-0102), by what sets each apart. */
private val THEMES = mapOf(
    "dusk" to "साँझ: a black without colour, teal in the shade",
    "soot" to "काजल: a slightly warmer black, no red",
    "lac" to "लाख: red in the shade and the leaves",
    "day" to "दिन: paper and dark teal ink",
)

/** The app's settings, one for every workspace (ADR-0076), reached from the gear at the
 *  bar's end: *general* (the hubs it knows and which one it connects to, notifications,
 *  what is running), then a tab per workspace for its own. It opens on [start]'s tab, the
 *  workspace in front, or on *general* with none. */
@OptIn(ExperimentalMaterial3Api::class)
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
) {
    var tab by remember(start) { mutableStateOf(start) }
    var keys by remember { mutableStateOf(false) }
    var editing by remember { mutableStateOf<HubProfile?>(null) }
    // A first start shows its three ways in (add, pair, demo) rather than opening the form.
    var adding by remember { mutableStateOf(false) }
    val clipboard = LocalClipboardManager.current
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Settings") },
                navigationIcon = {
                    if (back != null) IconButton(onClick = back) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp),
        ) {
            Row(Modifier.fillMaxWidth().padding(bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                for (t in listOf<Workspace?>(null) + (Workspace.entries - Workspace.More)) {
                    val on = t == tab
                    Text(
                        t?.label ?: "general",
                        fontFamily = Mono,
                        fontSize = 12.5.sp,
                        color = if (on) Flame.Text else Flame.Dim,
                        modifier = Modifier
                            .clip(MaterialTheme.shapes.small)
                            .background(if (on) Flame.S2 else Color.Transparent)
                            .clickable { tab = t }
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                    )
                }
            }
            when (tab) {
            null -> {
            Heading("Hubs")
            Group {
                for (h in model.conn.hubs) {
                    HubRow(model, h, edit = { editing = h })
                    Divider()
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { adding = true }
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                ) {
                    Icon(Icons.Filled.Add, null, tint = MaterialTheme.colorScheme.primary)
                    Text("Add a hub", style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(start = 16.dp))
                }
                Divider()
                // A link from `saarthi ctl pair`, for when the camera is not at hand.
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable {
                            val text = clipboard.getText()?.text.orEmpty()
                            if (!model.conn.pairFrom(text)) model.conn.say("No pairing link on the clipboard: copy the one `saarthi ctl pair --link` prints")
                        }
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                ) {
                    Icon(Icons.Filled.ContentPaste, null, tint = MaterialTheme.colorScheme.primary)
                    Text("Paste a pairing link", style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(start = 16.dp))
                }
                if (model.conn.hubs.isEmpty()) {
                    Divider()
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(onClick = tryDemo)
                            .padding(horizontal = 16.dp, vertical = 14.dp),
                    ) {
                        Icon(Icons.Filled.PlayArrow, null, tint = MaterialTheme.colorScheme.primary)
                        Column(Modifier.padding(start = 16.dp)) {
                            Text("Try the demo", style = MaterialTheme.typography.bodyLarge)
                            Text(
                                "A recorded session to look around in, with no hub",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
            Text(
                "To pair this phone, run `saarthi ctl pair --phone-token-file <file>` on a machine with " +
                    "saarthi and scan the code with the camera.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = 4.dp, end = 4.dp, top = 8.dp),
            )
            Text(
                "The app connects to the selected hub: through a tailnet device of its own when the hub " +
                    "has an auth key, otherwise through the phone's own network, such as the Tailscale app.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(start = 4.dp, end = 4.dp, top = 8.dp),
            )

            }
            Workspace.Agents -> {
            // The named Claude tokens the hub holds (ADR-0039): expiry, usage, which machines
            // use each by default.
            if (model.conn.claudeTokens.isNotEmpty()) {
                Heading("Claude accounts")
                Group {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(onClick = openAccounts)
                            .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp),
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text("Claude accounts", style = MaterialTheme.typography.bodyLarge)
                            Text(
                                model.conn.claudeTokens.joinToString(" · ") { it.name } + " · their usage, expiry and machines",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
            Heading("Statistics")
            Group {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(onClick = openStats)
                        .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Statistics", style = MaterialTheme.typography.bodyLarge)
                        Text(
                            "Tokens, turns and time by project, account, model or machine",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            Heading("Display")
            Group {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { model.agents.toggleWrap() }
                        .padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Wrap long lines", style = MaterialTheme.typography.bodyLarge)
                        Text(
                            "Code, diffs and tool output wrap instead of scrolling sideways",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(checked = model.agents.wrap, onCheckedChange = { model.agents.toggleWrap() })
                }
                Divider()
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { model.agents.toggleOpenTurns() }
                        .padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Show every step", style = MaterialTheme.typography.bodyLarge)
                        Text(
                            "Between what Claude says, instead of folded under one line",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(checked = model.agents.openTurns, onCheckedChange = { model.agents.toggleOpenTurns() })
                }
                Divider()
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { model.agents.letLineScroll(!model.agents.lineScrolls) }
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("To try: the steps' line scrolls", style = MaterialTheme.typography.bodyLarge)
                        Text(
                            "On, each turn's line is at its place in the conversation. Off, the one you read stays at the top.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(checked = model.agents.lineScrolls, onCheckedChange = { model.agents.letLineScroll(it) })
                }
            }
            }
            Workspace.More -> {}
            Workspace.Yajna -> Caption("Nothing to set for yajna yet: its notebooks keep their own settings.")
            Workspace.Machines -> {
            Heading("Terminal")
            Group {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { keys = true }
                        .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 12.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Keys above the keyboard", style = MaterialTheme.typography.bodyLarge)
                        Text(
                            model.machines.keyBar.joinToString(" "),
                            style = MonoMeta,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            }
            }
            if (tab == null) {
            Heading("Look")
            Group {
                Choice("Theme", Look.palette.name, Palettes.All.map { it.name to it.name }, Look.palette.name, THEMES) { name ->
                    Look.choose(model.conn.prefs, Palettes.All.first { it.name == name })
                }
                Divider()
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { Look.showHindi(model.conn.prefs, !Look.hindi) }
                        .padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Hindi", style = MaterialTheme.typography.bodyLarge)
                        Text(
                            "A pane's name in Hindi beside the English; off, the English alone",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(checked = Look.hindi, onCheckedChange = { Look.showHindi(model.conn.prefs, it) })
                }
            }
            Heading("Notifications")
            val context = LocalContext.current
            var link by remember { mutableStateOf(LinkService.enabled(context)) }
            // Looked at again each time Settings is shown: the answer comes from a system screen.
            var unrestricted by remember { mutableStateOf(LinkService.unrestricted(context)) }
            androidx.lifecycle.compose.LifecycleResumeEffect(Unit) {
                unrestricted = LinkService.unrestricted(context)
                onPauseOrDispose { }
            }
            Group {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { link = !link; LinkService.setEnabled(context, link) }
                        .padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text("Hold a link to the hub", style = MaterialTheme.typography.bodyLarge)
                        Text(
                            "Notifications come straight from the hub, over its tailnet, with no push server or " +
                                "ntfy app; a silent notification shows while it holds the link. Off, they come " +
                                "through UnifiedPush.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(checked = link, onCheckedChange = { link = it; LinkService.setEnabled(context, it) })
                }
                if (link && !unrestricted) {
                    Divider()
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable {
                                context.startActivity(
                                    android.content.Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS)
                                        .setData(android.net.Uri.parse("package:${context.packageName}")),
                                )
                            }
                            .padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text("Let it run in the background", style = MaterialTheme.typography.bodyLarge, color = Flame.Hot)
                            Text(
                                "Android's battery saving cuts the link while the phone sleeps; let saarthi " +
                                    "keep it, as the ntfy app does.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }

            Heading("About")
            val pkg = remember { context.packageManager.getPackageInfo(context.packageName, 0) }
            val core = remember { runCatching { coreVersion() }.getOrDefault("not loaded") }
            Group {
                Fact("App", "saarthi ${pkg.versionName}")
                Divider()
                Fact("Core", "saarthi-core $core")
                Divider()
                Fact("Phone", "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}")
            }
            }
            Spacer(Modifier.height(32.dp))
        }
    }
    if (keys) KeyBarEditor(model.machines.keyBar, model.machines::changeKeyBar) { keys = false }
    val paired = model.conn.pairing
    if (paired != null) {
        // A hub from a pairing link: shown in full, added only when saved.
        HubEditor(
            initial = paired,
            first = model.conn.hubs.isEmpty(),
            dismiss = { model.conn.pairing = null },
            save = { model.conn.saveHub(it); model.conn.pairing = null },
            delete = null,
            isNew = true,
        )
    } else if (adding || editing != null) {
        HubEditor(
            initial = editing,
            first = model.conn.hubs.isEmpty(),
            dismiss = { adding = false; editing = null },
            save = { model.conn.saveHub(it); adding = false; editing = null },
            delete = editing?.let { h -> { model.conn.removeHub(h.id); editing = null } },
            forgetTailnet = editing?.let { h -> { model.conn.forgetTailnet(h.id); editing = null } },
        )
    }
}

@Composable
private fun HubRow(model: HubModel, h: HubProfile, edit: () -> Unit) {
    val active = h.id == model.conn.activeId
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(enabled = !active) { model.conn.activate(h.id) }
            .padding(start = 4.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
    ) {
        RadioButton(selected = active, onClick = { if (!active) model.conn.activate(h.id) })
        Column(Modifier.weight(1f).padding(start = 4.dp)) {
            Text(h.title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                h.address.trim(),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (active) {
                val (text, bad) = when (model.conn.link) {
                    Link.Connected -> "Connected" to false
                    Link.Connecting -> "Connecting…" to false
                    Link.Reconnecting -> "Reconnecting…" to true
                    Link.Disconnected -> (model.conn.connectError ?: "Not connected") to true
                }
                Text(
                    text,
                    style = MaterialTheme.typography.bodySmall,
                    color = if (bad) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
                )
            }
        }
        IconButton(onClick = edit) { Icon(Icons.Filled.Edit, "Edit ${h.title}") }
    }
}

@Composable
private fun Fact(label: String, value: String) {
    Row(
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp),
    ) {
        Text(label, style = MaterialTheme.typography.bodyLarge)
        Text(
            value,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 16.dp),
        )
    }
}

/** Adds a hub or edits one: its name, address and client token. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun HubEditor(
    initial: HubProfile?,
    first: Boolean,
    dismiss: () -> Unit,
    save: (HubProfile) -> Unit,
    delete: (() -> Unit)?,
    isNew: Boolean = initial == null,
    forgetTailnet: (() -> Unit)? = null,
) {
    var name by remember { mutableStateOf(initial?.name ?: "") }
    var address by remember { mutableStateOf(initial?.address ?: "") }
    var token by remember { mutableStateOf(initial?.token ?: "") }
    var showToken by remember { mutableStateOf(false) }
    var tailnetKey by remember { mutableStateOf(initial?.tailnetKey ?: "") }
    var tailnetHost by remember { mutableStateOf(initial?.tailnetHost ?: "") }
    var showKey by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    val draft = HubProfile(
        id = initial?.id ?: java.util.UUID.randomUUID().toString(), name = name.trim(), address = address.trim(), token = token.trim(),
        tailnetKey = tailnetKey.trim(), tailnetHost = tailnetHost.trim(),
        tailnetEpoch = initial?.tailnetEpoch ?: 0,
    )
    var confirmForget by remember { mutableStateOf(false) }

    Dialog(
        onDismissRequest = dismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(if (isNew) "Add a hub" else "Edit hub") },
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
                        enabled = address.isNotBlank() && token.isNotBlank(),
                        onClick = {
                            val a = draft.address
                            save(draft.copy(address = if ("://" in a) a else "http://$a"))
                        },
                        contentPadding = PaddingValues(vertical = 14.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(if (initial == null && first) "Save and connect" else "Save") }
                }
            },
        ) { padding ->
            Column(
                Modifier
                    .fillMaxSize()
                    .padding(padding)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Spacer(Modifier.size(4.dp))
                OutlinedTextField(
                    address, { address = it },
                    label = { Text("Address") },
                    placeholder = { Text("http://hub:7700") },
                    supportingText = { Text("The hub's control service, as this phone reaches it") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    token, { token = it },
                    label = { Text("Client token") },
                    supportingText = { Text("A line of the hub's client-token file") },
                    singleLine = true,
                    visualTransformation = if (showToken) VisualTransformation.None else PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    trailingIcon = {
                        IconButton(onClick = { showToken = !showToken }) {
                            Icon(
                                if (showToken) Icons.Filled.VisibilityOff else Icons.Filled.Visibility,
                                if (showToken) "Hide token" else "Show token",
                            )
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    name, { name = it },
                    label = { Text("Name (optional)") },
                    placeholder = { Text(draft.host.ifBlank { "home" }) },
                    supportingText = { Text("What the app calls it; the address's host without one") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Heading("Tailnet")
                OutlinedTextField(
                    tailnetKey, { tailnetKey = it },
                    label = { Text("Auth key (optional)") },
                    supportingText = {
                        Text(
                            "With a key the app joins the hub's tailnet as a device of its own, whatever " +
                                "network the Tailscale app is on; without one it uses the phone's network. " +
                                "Kept on this phone, encrypted."
                        )
                    },
                    singleLine = true,
                    visualTransformation = if (showKey) VisualTransformation.None else PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    trailingIcon = {
                        IconButton(onClick = { showKey = !showKey }) {
                            Icon(
                                if (showKey) Icons.Filled.VisibilityOff else Icons.Filled.Visibility,
                                if (showKey) "Hide key" else "Show key",
                            )
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                )
                if (tailnetKey.isNotBlank()) {
                    OutlinedTextField(
                        tailnetHost, { tailnetHost = it },
                        label = { Text("Device name (optional)") },
                        placeholder = { Text(HubProfile.defaultTailnetHost()) },
                        supportingText = { Text("This phone's machine name on the hub's tailnet") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (forgetTailnet != null && initial?.viaTailnet == true) {
                    TextButton(onClick = { confirmForget = true }) { Text("Forget this phone's tailnet identity") }
                    Text(
                        "When joining fails (the key was revoked, or the device removed or expired), the phone " +
                            "joins again as a new device with the key above. A changed key does this by itself.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 12.dp),
                    )
                }
                if (delete != null) {
                    TextButton(onClick = { confirmDelete = true }) {
                        Text("Remove this hub", color = MaterialTheme.colorScheme.error)
                    }
                }
                Spacer(Modifier.height(24.dp))
            }
        }
    }
    if (confirmForget && forgetTailnet != null) {
        AlertDialog(
            onDismissRequest = { confirmForget = false },
            title = { Text("Forget the tailnet identity?") },
            text = {
                Text(
                    "This phone joins ${initial?.title}'s tailnet again as a new device, with the auth key saved here. " +
                        "The old device stays in the tailnet until you remove it in the admin console; until then " +
                        "the new one may get a name with -1 after it."
                )
            },
            confirmButton = { TextButton(onClick = { confirmForget = false; forgetTailnet() }) { Text("Forget") } },
            dismissButton = { TextButton(onClick = { confirmForget = false }) { Text("Cancel") } },
        )
    }
    if (confirmDelete && delete != null) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Remove ${initial?.title}?") },
            text = {
                Text(
                    "Its address, token and tailnet identity are forgotten on this phone. The hub itself is " +
                        "not touched; a tailnet device stays in the tailnet until you remove it there."
                )
            },
            confirmButton = {
                TextButton(onClick = { confirmDelete = false; delete() }) {
                    Text("Remove", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Cancel") } },
        )
    }
}
