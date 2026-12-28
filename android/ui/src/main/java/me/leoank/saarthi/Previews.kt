package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp

// The parts of the design, each by itself (docs/design, *The parts*). In Android Studio, or on a
// device with a debug build:
//   adb shell am start -n <package>/androidx.compose.ui.tooling.PreviewActivity \
//     --es composable me.leoank.saarthi.PreviewsKt.SignsPreview

@Composable
private fun On(palette: Palette = Palettes.Dusk, hindi: Boolean = true, content: @Composable ColumnScope.() -> Unit) = SaarthiTheme(palette, hindi) {
    Column(Modifier.width(412.dp).background(paint.ground).padding(vertical = 24.dp), content = content)
}

@Preview
@Composable
fun HeadlinesPreview() = On {
    for (pane in Pane.entries) Headline(pane, Modifier.padding(top = 24.dp, bottom = 12.dp), note = if (pane.ordinal % 2 == 0) "2" else "2m")
}

@Preview
@Composable
fun HeadlinesInEnglishPreview() = On(hindi = false) {
    for (pane in Pane.entries) Headline(pane, Modifier.padding(top = 24.dp, bottom = 12.dp), note = "2")
}

@Preview
@Composable
fun SignsPreview() = Themes {
    Lines { for (sign in Sign.entries) Line(Modifier.step(40.dp), sign = { SignMark(sign) }) { Words(sign.name) } }
}

@Preview
@Composable
fun WheelsPreview() = On {
    Row(Modifier.padding(20.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        for (size in listOf(16, 24, 48, 96)) Wheel(size.dp)
        Dial(0.38f, 80.dp)
        Wordmark()
    }
}

@Preview
@Composable
fun IconsPreview() = On {
    for (row in listOf("plan ask edits auto bypass", "model account machine folder fork", "prompt photo mic enter stop queue", "back down next close plus find copy awake"))
        Row(Modifier.padding(horizontal = 20.dp, vertical = 12.dp), Arrangement.spacedBy(24.dp)) { for (name in row.split(' ')) Glyph(name, paint.text) }
    Row(Modifier.padding(20.dp), Arrangement.spacedBy(24.dp)) { for (level in 0..4) Effort(level, paint.text) }
}

@Preview
@Composable
fun SealsPreview() = Themes {
    val names = listOf("orchard", "lantern", "cobalt", "juniper", "saddle", "thimble", "quarry", "meadow")
    for (size in listOf(40, 24, 18)) Row(Modifier.padding(horizontal = 20.dp, vertical = 6.dp), Arrangement.spacedBy(6.dp)) {
        val given = ArrayList<SealOf>()
        for (name in names) {
            given += sealFrom(SealKind.Machine, name, given)
            CompositionLocalProvider(LocalSeals provides mapOf(SealKind.Machine to mapOf(name to given.last()))) { Seal(name, size.dp, off = size == 40 && name == "meadow") }
        }
    }
    for (kind in SealKind.entries) for (size in listOf(40, 18)) Row(Modifier.padding(horizontal = 20.dp, vertical = 6.dp), Arrangement.spacedBy(6.dp)) { for (o in kind.objects) CompositionLocalProvider(LocalSeals provides mapOf(kind to mapOf(o to SealOf(o, "sea", listOf(0, 3, 5))))) { Seal(o, size.dp, kind = kind) } }
    Row(Modifier.padding(20.dp), Arrangement.spacedBy(8.dp)) { Seal("orchard", 96.dp); Seal("lantern", 72.dp) }
}

@Preview
@Composable
fun FramePreview() = SaarthiTheme(Palettes.Dusk, true) {
    Box(Modifier.width(412.dp).height(200.dp)) { Frame(lit = { 2f }, place = Whereabouts().apply { at = { 0.8f } }) {} }
}

@Preview
@Composable
fun RowsPreview() = Themes {
    SessionLines(Sign.NeedsYou, "Retry failed uploads", "26m", "allow git push origin retry-queue", "heron", "parcel:retry-queue", "work") {}
    SessionLines(Sign.Works, "Move the parser to a state machine", "12m", "Lexer tests pass, the table is next", "kestrel", "quill:parser", "personal") {}
    SessionLines(Sign.Failed, "Rename the config key", "2h", "2 of 214 tests failed", "laptop", "aviary:main", "work") {}
}

@Preview
@Composable
fun NewSessionPreview() = On {
    val deeds = listOf(Pane.NewSession, Pane.NewProject, Pane.NewShell, Pane.Search).map { Deed(it.name, it, "", note = { On("heron") }) {} }
    for (tab in deeds.indices) Box(Modifier.height(96.dp)) { Area(deeds, tab, Passing(tab), remember { mutableStateOf(null) }, remember { SnackbarHostState() }) {} }
}

@Preview
@Composable
fun PromptPreview() = On {
    Headline(Pane.Prompt)
    Lines(foot = 32.dp) { ButtonLine(Modifier.step(35.dp), sign = { GlyphSign("prompt", paint.text) }, buttons = { GlyphButton("enter", "Send", paint.text) {} }) { Writing(TextFieldValue("Keep the apostrophe, and add a case for \"rock 'n' roll\""), {}, "what next?") } }
    Hairline()
    Headline(Pane.Asks, Modifier.padding(top = 40.dp), note = "2m", count = false)
    Box(Modifier.padding(start = 22.dp, top = 16.dp)) { Niche() }
}

@Preview
@Composable
fun ButtonsPreview() = On {
    Act("interrupt", "this turn only", icon = "stop") {}
    Act("about this session", "19% full", leads = true) {}
    Act("end the session", "asks first", icon = "close", bad = true) {}
    Acts { Ask("add a hub") {}; Ask("stop it", bad = true) {} }
    Ends("start it", "on heron") {}
    Ends("start it", "on heron", works = true) {}
    Ends("answer", "choose first", enabled = false) {}
    Ends("end it", bad = true, keep = "keep it") {}
    Ends("interrupt and send", bad = true, keep = "let it work") {}
}

/** The same in each of the four. */
@Composable
private fun Themes(content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.verticalScroll(rememberScrollState())) { for (palette in Palettes.All) On(palette, content = content) }
