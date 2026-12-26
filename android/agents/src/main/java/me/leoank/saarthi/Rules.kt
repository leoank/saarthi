package me.leoank.saarthi

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONArray
import org.json.JSONObject
import uniffi.saarthi_core.Question
import uniffi.saarthi_core.showsWhole

// What decides which request, session or prompt a touch is for, apart from the screens, so that it is
// tested without one.

/** What a person has begun to answer to one request, kept by it: the screen that shows it is built anew when
 *  the phone is folded, may show another request meanwhile, and goes when Android ends the app. */
class Reply(kept: JSONObject = JSONObject()) {
    /** The answers chosen, by question. */
    val chosen = mutableStateMapOf<String, List<String>>()
    /** One's own words, by question. */
    val words = mutableStateMapOf<String, String>()
    var denying by mutableStateOf(false)
    var why by mutableStateOf("")

    /** The end of the call that is to be allowed was in view, since the app runs: till then it is not allowed. */
    var seen by mutableStateOf(false)
    /** It was gone on in: it has the height of the page. */
    var grown by mutableStateOf(false)

    /** Which of several questions is shown; as many as there are: all of them, to be looked over before they go. */
    var at by mutableIntStateOf(0)

    fun answered(q: Question): Boolean = words[q.question].orEmpty().isNotBlank() || chosen[q.question].orEmpty().isNotEmpty()

    init {
        kept.optJSONObject("chosen")?.let { c -> for (q in c.keys()) c.getJSONArray(q).let { a -> chosen[q] = List(a.length(), a::getString) } }
        kept.optJSONObject("words")?.let { w -> for (q in w.keys()) words[q] = w.getString(q) }
        why = kept.optString("why")
        denying = kept.optBoolean("denying")
        at = kept.optInt("at")
    }

    /** As it is written down; null while nothing is chosen or written. */
    fun kept(): JSONObject? {
        val picked = chosen.filterValues { it.isNotEmpty() }
        val own = words.filterValues { it.isNotBlank() }
        if (picked.isEmpty() && own.isEmpty() && why.isBlank()) return null
        return JSONObject().put("chosen", JSONObject(picked.mapValues { JSONArray(it.value) })).put("words", JSONObject(own.toMap()))
            .put("why", why).put("denying", denying).put("at", at)
    }

    /** What goes to Claude. */
    fun answers(questions: List<Question>): Map<String, List<String>> = questions.associate { q ->
        val own = words[q.question].orEmpty().trim()
        q.question to if (own.isNotEmpty()) listOf(own) else chosen[q.question].orEmpty()
    }

    /** To the next that is still open, from here on and round, or to all of them. */
    fun goOn(questions: List<Question>) { at = next(questions) }

    fun next(questions: List<Question>): Int =
        (1..questions.size).map { (at + it) % questions.size }.firstOrNull { it != at && !answered(questions[it]) } ?: questions.size

    /** An answer that is chosen, or taken back where there may be several. */
    fun pick(q: Question, option: String) {
        words[q.question] = ""
        val now = chosen[q.question].orEmpty()
        chosen[q.question] = if (!q.multiSelect) listOf(option) else if (option in now) now - option else now + option
    }

    /** What was typed for the question that is shown: the number of an answer, several of them where they may be, or one's own words. */
    fun say(questions: List<Question>, text: String) {
        val q = questions.getOrNull(at) ?: return
        val named = text.split(' ', ',').filter { it.isNotBlank() }.map { q.options.getOrNull((it.trimEnd('.').toIntOrNull() ?: 0) - 1) }
        if (named.isNotEmpty() && null !in named && (q.multiSelect || named.size == 1)) {
            words[q.question] = ""
            chosen[q.question] = named.filterNotNull().distinct()
        } else {
            chosen.remove(q.question)
            words[q.question] = text.trim()
        }
        goOn(questions)
    }
}

/** Whether a notification may offer *Allow*: closed, it has one line for its [title] and one for its [body], and what is cut there is
 *  not seen. So only when each of them fits, the hub says that the body is [whole], and the call stays in its sandbox. A hub of before
 *  0.31 says neither. [room]: the letters a line has, fewer when they are [larger]. */
fun allowedFromNotification(title: String, body: String, whole: Boolean?, sandboxOff: Boolean?, larger: Float = 1f, room: Int = 36, shows: (String) -> Boolean = ::showsWhole): Boolean =
    whole == true && sandboxOff == false && body.isNotBlank() && listOf(title, body).all { it.length * larger <= room && shows(it) }

/** What each of several questions is called where all are named: by its header, by its number where it has none, and by both where
 *  two have the same. */
fun namesOf(questions: List<Question>): List<String> {
    val headers = questions.map { it.header.trim().lowercase() }
    return headers.mapIndexed { i, h -> if (h.isEmpty()) "question ${i + 1}" else if (headers.count { it == h } > 1) "$h ${i + 1}" else h }
}

/** Keeps a touch from what has just come under the finger: when the requests that are shown change, one that
 *  leaves moves the next into its place, and nothing is allowed for [WAIT] ms. */
class Settling(private val now: () -> Long) {
    private var shown: List<String>? = null
    private var since = 0L

    fun show(ids: List<String>) {
        if (ids == shown) return
        shown = ids
        since = now()
    }

    fun ready(): Boolean = now() - since >= WAIT

    companion object { const val WAIT = 400L }
}

/** Whom the words on the prompt's line were begun for: a request, or Claude when none was asked for (null).
 *  When that changes while they are written they are not sent as something else unseen. */
class Addressed {
    private var to: String? = null
    private var written = false

    fun typed(text: String, asked: String?) {
        if (text.isBlank()) written = false
        else if (!written) {
            written = true
            to = asked
        }
    }

    /** Whether they may go to [asked]; if not, they are for it from now on. */
    fun may(asked: String?): Boolean = (!written || to == asked).also { to = asked }
}

/** Whether a conversation keeps to its end. It does until somebody scrolls away from there, by a finger, a
 *  wheel or a screen reader alike, or opens something in it; our own scrolling says nothing. */
class Following {
    var on by mutableStateOf(true)
    private var theirs = false

    /** The list [scrolls] or has come to rest, by [ours] or not, with its end in sight or not. */
    fun saw(scrolls: Boolean, ours: Boolean, atEnd: Boolean) {
        if (scrolls) theirs = !ours
        else if (theirs) {
            theirs = false
            on = atEnd
        }
    }
}

/** What *interrupt* does with what is on the prompt's line. */
enum class Interrupts {
    /** There is nothing on it, or another prompt is still on its way to the hub, which takes one at a time. */
    Alone,
    /** The words go in with it. */
    WithWords,
    /** Photos ride on a prompt only: interrupt, then send it. */
    ThenPrompt,
}

fun interrupts(text: String, photos: Int, outgoing: Boolean): Interrupts = when {
    outgoing || text.isBlank() && photos == 0 -> Interrupts.Alone
    photos > 0 -> Interrupts.ThenPrompt
    else -> Interrupts.WithWords
}

/** Why a session cannot be started now, or null: [machine] is what was chosen, null when it takes none at
 *  the moment, and [name] what it is called. */
fun cannotStart(machine: String?, name: String?, cwd: String): String? = when {
    machine == null -> "${name ?: "that machine"} is off"
    cwd.isBlank() -> "choose a folder"
    else -> null
}

/** A project that was given here, over [was], until the hub says anything but that. */
class Given(private val was: String, private val now: String) {
    fun over(said: String): String = if (said == was) now else said
    fun done(said: String): Boolean = said != was
}
