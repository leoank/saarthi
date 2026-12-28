package me.leoank.saarthi

import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.saarthi_core.CodePart
import uniffi.saarthi_core.CodeRun
import uniffi.saarthi_core.codeRuns
import uniffi.saarthi_core.commandRuns

/** The language of a shell command, which has a reader of its own. */
const val COMMAND = "$"

/** What was read, by language and text: a page takes the core some milliseconds, a language's first text up to a tenth of a second. */
private object Read {
    private val kept = object : LruCache<Pair<String, String>, List<CodeRun>>(1_000_000) {
        override fun sizeOf(key: Pair<String, String>, value: List<CodeRun>) = key.second.length + 64
    }
    // One at a time, and never on the thread that draws.
    private val reader = Dispatchers.Default.limitedParallelism(1)

    fun now(text: String, lang: String): List<CodeRun>? = kept.get(lang to text)

    suspend fun later(text: String, lang: String): List<CodeRun> = withContext(reader) {
        now(text, lang) ?: (if (lang == COMMAND) commandRuns(text) else codeRuns(text, lang)).also { kept.put(lang to text, it) }
    }
}

/** [text] with its parts told by three quiet colours (docs/design, *Code*); [lang] is a fence's word, a file's name, or [COMMAND], and
 *  empty for none. It is plain until they are there, which for what scrolls by is never; then colour comes and no letter moves. Where
 *  one decides by it, nothing in it is dim: [clear]. */
@Composable
fun codeOf(text: String, lang: String, clear: Boolean = false): AnnotatedString {
    if (lang.isEmpty() || text.isEmpty()) return remember(text) { AnnotatedString(text) }
    val runs by produceState(remember(text, lang) { Read.now(text, lang) }, text, lang) {
        value = Read.now(text, lang)
        if (value == null) {
            delay(80)
            value = Read.later(text, lang)
        }
    }
    val p = paint
    return remember(runs, text, p, clear) { runs?.let { inked(it, p, clear) } ?: AnnotatedString(text) }
}

private fun inked(runs: List<CodeRun>, p: Palette, clear: Boolean): AnnotatedString = buildAnnotatedString {
    for (r in runs) {
        val style = when (r.part) {
            CodePart.PLAIN, CodePart.JOINT -> null
            CodePart.PROGRAM -> SpanStyle(p.codeWord, fontWeight = FontWeight.SemiBold)
            CodePart.KEYWORD -> SpanStyle(p.codeWord)
            CodePart.NAME -> SpanStyle(fontWeight = FontWeight.SemiBold)
            CodePart.TEXT -> SpanStyle(p.codeText)
            CodePart.NUMBER, CodePart.VARIABLE, CodePart.FLAG -> SpanStyle(p.codeValue)
            CodePart.COMMENT -> SpanStyle(if (clear) p.textSoft else p.textDim)
        }
        if (style == null) append(r.text) else withStyle(style) { append(r.text) }
    }
}

/** The lines of [text]; as many as `lines()` has. */
fun AnnotatedString.lined(): List<AnnotatedString> {
    val out = ArrayList<AnnotatedString>()
    var from = 0
    while (true) {
        val to = text.indexOf('\n', from)
        if (to < 0) return out.also { it += subSequence(from, length) }
        out += subSequence(from, to)
        from = to + 1
    }
}
