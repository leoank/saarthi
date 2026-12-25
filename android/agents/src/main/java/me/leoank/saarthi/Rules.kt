package me.leoank.saarthi

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

// What decides which request, session or prompt a touch is for, apart from the screens, so that it is
// tested without one.

/** What a person has begun to answer to one request, kept by it while the app runs: the screen that shows it
 *  is built anew when the phone is folded, and may show another request meanwhile. */
class Reply {
    /** The answers chosen, by question. */
    val chosen = mutableStateMapOf<String, List<String>>()
    /** One's own words, by question. */
    val words = mutableStateMapOf<String, String>()
    var denying by mutableStateOf(false)
    var why by mutableStateOf("")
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

/** Does [call] for each, one failing holding up none, and says for which it failed and why the first did. */
suspend fun <T> each(all: List<T>, call: suspend (T) -> Unit): Pair<List<T>, Exception?> {
    var why: Exception? = null
    val failed = all.filter { x ->
        try {
            call(x)
            false
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            if (why == null) why = e
            true
        }
    }
    return failed to why
}
