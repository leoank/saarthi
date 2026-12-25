package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.NotebookInfo
import uniffi.saarthi_core.shortPath

/** Every node's notebooks, from its `yajna` service (ADR-0053), under the machine they are on; [here] is the one that stands beside. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NotebooksScreen(model: YajnaModel, snackbar: SnackbarHostState, openAccounts: () -> Unit, here: String? = null, open: (NotebookInfo) -> Unit) {
    val conn = model.conn
    val p = paint
    LaunchedEffect(conn.link) { if (conn.link == Link.Connected) model.loadNotebooks() }
    val offering = conn.nodes.filter { NOTEBOOK_SERVICE in it.services }.sortedWith(compareByDescending<NodeInfo> { it.connected }.thenBy { it.name })
    Box(Modifier.fillMaxSize()) {
        PullToRefreshBox(isRefreshing = false, onRefresh = model::loadNotebooks, modifier = Modifier.fillMaxSize()) {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
                item(key = "top") {
                    val near = conn.claudeTokens.filter { it.fiveHourPct != null }.maxByOrNull { it.fiveHourPct!! }
                    PageTop(near?.let { (it.fiveHourPct!! / 100).toFloat() }, near?.name.orEmpty(), openAccounts)
                }
                item(key = "head") { Headline(Pane.Notebooks, Modifier.padding(top = 25.dp, bottom = 5.dp), note = model.notebooks.values.sumOf { it.size }.takeIf { it > 0 }?.toString().orEmpty()) }
                if (offering.isEmpty()) item(key = "none") {
                    Lines { Line(Modifier.step(30.dp)) { Words(if (conn.link == Link.Connected) "No notebooks yet. A node offers its machine's when its services file names yajna; the node guide says how." else "waiting for ${conn.hubName}", color = p.textSoft, lines = 5) } }
                }
                for (node in offering) {
                    item(key = "n" + node.id) {
                        Lines(foot = 7.dp) { Line(Modifier.step(37.dp), sign = { Seal(node.name, 18.dp, off = !node.connected) }) { Words(node.name, color = p.textSoft, strong = true) } }
                    }
                    val books = model.notebooks[node.id]
                    val error = model.notebookErrors[node.id]
                    val said = when {
                        !node.connected -> "off, last seen ${shortAge(node.lastSeenMs)} ago"
                        error != null -> error
                        books == null -> "one moment"
                        books.isEmpty() -> "none on this machine"
                        else -> null
                    }
                    if (said != null) item(key = "s" + node.id) { Lines(foot = 11.dp, hang = true) { Line(Modifier.step(17.dp)) { Words(said, color = if (error != null && node.connected) p.bad else p.textDim, lines = 4) } } }
                    else items(books!!, key = { "b" + node.id + it.namespace }) { b ->
                        Lines(Modifier.press("Open the notebook") { open(b) }, foot = 11.dp, hang = true) {
                            Line(Modifier.step(23.dp), sign = if (b.nodeId + b.url == here) ({ SignMark(Sign.Here) }) else null, end = { Words(if (b.shape == "lab") "many projects" else "one project", color = p.textDim) }) { Words(b.namespace, strong = true) }
                            Line(Modifier.step(20.dp)) { Words(shortPath(b.path), color = p.textDim) }
                        }
                    }
                }
            }
        }
        Notices(snackbar, Modifier.align(Alignment.BottomCenter))
    }
}

/** One notebook's pages, as its node's `yajna serve` renders them, in a web view fed
 *  through the hub (ADR-0056). */
@Composable
fun NotebookScreen(
    model: YajnaModel,
    snackbar: SnackbarHostState,
    nodeId: String,
    namespace: String,
    url: String,
    back: () -> Unit,
) {
    val context = LocalContext.current
    // Kept by the model, so coming back to it finds the page as it was (ADR-0076).
    val page = remember(nodeId, url) { model.page(context, nodeId, url) }
    val view = page.view
    val relay = page.relay
    DisposableEffect(page) { onDispose { page.hide() } }
    val loading = page.loading
    BackHandler(enabled = page.canGoBack) { view.goBack() }
    Column(Modifier.fillMaxSize()) {
        PageHead(namespace, back = back, end = {
            Row {
                Quiet("files", modifier = Modifier.padding(horizontal = 8.dp)) { view.loadUrl(relay.origin + url + "files/") }
                Quiet(if (loading) "loading" else "reload", modifier = Modifier.padding(start = 8.dp)) { view.reload() }
            }
        })
        Box(Modifier.weight(1f)) {
            AndroidView(factory = { page.show(context); view }, modifier = Modifier.fillMaxSize())
            Notices(snackbar, Modifier.align(Alignment.BottomCenter))
        }
    }
}
