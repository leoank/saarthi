package me.leoank.saarthi

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.rememberUpdatedState

/** A setting as it is looked for: by its [name], by what it [does], and by other [words] one may have for it. One that is
 *  [on] or off is switched where it was found; any other is gone to. */
private class Sought(val part: String, val name: String, val does: String, val words: String = "", val note: String = "", val on: Boolean? = null, val act: () -> Unit)

/** The act of *more*: every setting by its name and what it does, found as one writes. [go] opens the settings at a part, and there
 *  what the word after it says. */
@Composable
fun searchSettings(model: HubModel, go: (Workspace?, String) -> Unit, openAccounts: () -> Unit, openStats: () -> Unit): Deed {
    var field by remember { mutableStateOf(TextFieldValue("")) }
    val goes by rememberUpdatedState(go)
    val accounts by rememberUpdatedState(openAccounts)
    val stats by rememberUpdatedState(openStats)
    return remember(model) { Deed("settings", Pane.SearchSettings, "Search the settings") { r ->
        val p = paint
        val conn = model.conn
        val agents = model.agents
        val context = LocalContext.current
        var link by remember { mutableStateOf(LinkService.enabled(context)) }
        fun leads(what: () -> Unit) = { r.close(); what() }
        // Made anew only where something in it is another.
        val all = remember(conn.hubs.toList(), Look.palette, Look.hindi, link, agents.wrap, agents.openTurns) { conn.hubs.map { h -> Sought("general", h.title, "The hub at ${h.address.trim().removePrefix("http://")}: its address, token and tailnet key.", "hub server connect", act = leads { goes(null, "hub ${h.id}") }) } + listOf(
            Sought("general", "add a hub", "Connects this phone to another hub.", "server pair link address token tailnet", act = leads { goes(null, "add") }),
            Sought("general", "theme", "The colours of the whole app: dusk, soot, lac or day.", "look dark light night colour color mode", Look.palette.name, act = leads { goes(null, "theme") }),
            Sought("general", "Hindi beside the English", "The Hindi words in the headings.", "language look devanagari words", on = Look.hindi) { Look.showHindi(conn.prefs, !Look.hindi) },
            Sought("general", "hold a link to the hub", "Notifications come straight from the hub, not through a push server.", "notifications push unifiedpush background battery", on = link) { link = !link; LinkService.setEnabled(context, link) },
            Sought("agents", "accounts", "The Claude accounts of the hub, how much of each is used, and their models.", "claude login token expiry limit five hours week", act = leads { accounts() }),
            Sought("agents", "usage", "Tokens, cost and time by project, account, model or machine.", "statistics stats money tokens cost", act = leads { stats() }),
            Sought("agents", "wrap long lines", "Code, changes and output go on under themselves and do not scroll sideways.", "code diff scroll", on = agents.wrap) { agents.toggleWrap() },
            Sought("agents", "show every step", "Steps stand open between two things it said.", "fold tools calls", on = agents.openTurns) { agents.toggleOpenTurns() },
            Sought("machines", "keys over the keyboard", "Which keys stand under a shell, and in what order.", "shell terminal esc tab ctrl arrows", act = leads { goes(Workspace.Machines, "keys") }),
            Sought("general", "about", "Which version of the app and its core this is.", "version build", act = leads { goes(null, "") }),
        ) }
        val words = field.text.lowercase().split(' ').filter { it.isNotEmpty() }
        // One whose name has the words stands before one that only does what they say.
        val found = all.filter { s -> "${s.name} ${s.does} ${s.words} ${s.part}".lowercase().let { t -> words.all { it in t } } }.sortedByDescending { s -> words.count { it in s.name.lowercase() } }
        Lines(foot = 13.dp) {
            Line(Modifier.step(29.dp), sign = { GlyphSign("find", p.text) }, end = if (field.text.isEmpty()) null else ({
                GlyphButton("close", "Clear the search", p.textSoft, after = Guide.Bearing, modifier = Modifier.beside()) { field = TextFieldValue("") }
            })) { Writing(field, { field = it.copy(text = it.text.replace("\n", "")) }, "what do you want to change?", Modifier.focusRequester(r.focus), lines = 1) }
        }
        Hairline()
        CompositionLocalProvider(LocalFind provides field.text.trim()) {
            LazyColumn(contentPadding = PaddingValues(top = 5.dp, bottom = 16.dp), modifier = Modifier.fillMaxWidth().grows()) {
                if (found.isEmpty()) item { Lines(hang = true) { Line(Modifier.step(28.dp)) { Words("No setting is called that or does that.", color = p.textDim) } } }
                items(found, key = { all.indexOf(it) }) { s ->
                    Lines(Modifier.press(when (s.on) { true -> "Switch it off"; false -> "Switch it on"; null -> "Go to it" }, onClick = s.act), foot = 13.dp) {
                        Line(Modifier.step(25.dp), end = {
                            when (s.on) {
                                null -> androidx.compose.foundation.layout.Row {
                                    Words(s.note.ifEmpty { s.part }, Modifier.alignByBaseline(), color = p.textDim)
                                    Glyph("next", p.textDim, Modifier.padding(start = 12.dp, end = Guide.Bearing).beside().alignByBaseline())
                                }
                                else -> Words(if (s.on) "on" else "off", color = if (s.on) p.runBright else p.textDim, strong = s.on)
                            }
                        }) { Words(found(s.name)) }
                        Line(Modifier.step(20.dp)) { Words(found(s.does), color = p.textDim, lines = 3) }
                    }
                }
            }
        }
    } }
}
