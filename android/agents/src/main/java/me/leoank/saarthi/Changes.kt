package me.leoank.saarthi

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView

/** What a session changed (ADR-0095): yajna's changes view over the session's worktree, from the service its
 *  node lists as `changes`, shown in the web view the notebooks use; files open from it in yajna's
 *  viewers. */
@Composable
fun ChangesScreen(model: AgentsModel, nodeId: String, sessionId: String, back: () -> Unit) {
    val context = LocalContext.current
    var canGoBack by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(true) }
    val relay = remember(nodeId) { Relay(nodeId, CHANGES_SERVICE) { model.conn.connection } }
    val view = remember(nodeId, sessionId) {
        relay.webView(context, onHistory = { canGoBack = it }, onLoading = { loading = it }).apply { loadUrl("${relay.origin}/s/$sessionId/changes") }
    }
    DisposableEffect(view) {
        onDispose {
            relay.close()
            view.destroy()
        }
    }
    BackHandler(enabled = canGoBack) { view.goBack() }
    Column(Modifier.fillMaxSize()) {
        PageHead("what it changed", back = back, end = { Quiet(if (loading) "loading" else "reload") { view.reload() } })
        AndroidView(factory = { view }, modifier = Modifier.weight(1f).fillMaxWidth())
    }
}
