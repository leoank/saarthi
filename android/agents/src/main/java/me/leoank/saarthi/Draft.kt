package me.leoank.saarthi

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** What stands on the line of a session, or of the new-session form, and what the hub was last heard to have of it
 *  (ADR-0089). There is one for all screens that show it, and it belongs to the model, so that a prompt which is taken leaves the
 *  line wherever that is looked at by then.
 *
 *  [agreed] is what the hub and the line last both had, and [at] the hub's time of it. While the line says something else, that is
 *  still to be saved and no word of the hub's takes its place; an older word than the last is none. */
class Draft(text: String = "", agreed: String? = null, at: Long = 0) {
    var text by mutableStateOf(text)
        private set
    /** Null while it is not known: kept by an app that did not write it down. */
    var agreed: String? = agreed
        private set
    var at = at
        private set
    /** On its way to be saved, and one of which no answer came: it may reach the hub at any time. */
    private var saving: String? = null
    private var lost: String? = null
    /** On its way as a prompt, and what the hub said meanwhile. */
    private var going: String? = null
    private var meanwhile: String? = null
    /** Sent as a prompt, and nobody knows whether it arrived. */
    var unsure: String? = null
        private set
    private var id = ""
    /** The last word of what was taken, and when. */
    private var gone = Pair("", 0L)

    /** Whether the hub has to be told. */
    val unsaved: Boolean get() = going == null && saving == null && text != agreed.orEmpty()

    fun typed(to: String, now: Long) {
        // A keyboard that had not finished its word writes it again on the empty line; nobody writes one at once so soon.
        if (text.isEmpty() && to.length > 1 && to == gone.first && now - gone.second < AGAIN_MS) return
        if (agreed == null) agreed = text
        text = to
    }

    /** What the hub has: [said] at [ms] of its time. Of an empty one that is asked for it has no time, 0: then [asked] is what [at]
     *  was when it was asked, and with a newer word since the answer is old. */
    fun heard(said: String, ms: Long, asked: Long = -1) {
        if (ms in 1..at || ms == 0L && (asked != at || saving != null)) return
        if (ms > 0) at = ms
        // Our own, back again.
        if (said == saving || said == lost) {
            lost = null
            agreed = said
        } else if (going != null) meanwhile = said
        else settle(said)
    }

    private fun settle(said: String) {
        val was = agreed
        agreed = said
        if (was == null || text == was) text = said
    }

    /** What to save now, if anything is; [saved] has to follow. */
    fun save(): String? = text.takeIf { unsaved }?.also { saving = it }

    /** The hub has it, at [ms] of its time; null: it did not say. */
    fun saved(ms: Long?) {
        val was = saving
        saving = null
        if (ms == null) lost = was
        else if (ms > at) {
            at = ms
            agreed = was
        }
    }

    /** What stands there is on its way as a prompt, by this id: the same as before for one of which nobody said whether it arrived,
     *  so that sent again it goes out once. */
    fun goes(): String {
        if (text != unsure) id = java.util.UUID.randomUUID().toString()
        going = text
        unsure = null
        return id
    }

    /** [said] was taken as a prompt or an answer: it leaves the line, and what was written since stays. */
    fun taken(said: String, now: Long) {
        text = rest(said, text)
        gone = Pair(said.trim().takeLastWhile { !it.isWhitespace() }, now)
        going = null
        unsure = null
        meanwhile?.let { agreed = it }
        meanwhile = null
    }

    /** It was not taken, as far as is known: it stays. */
    fun failed() {
        unsure = going
        going = null
        meanwhile?.let(::settle)
        meanwhile = null
    }

    /** The session shows a [prompt]. True if it is the one of which nobody knew: it leaves the line, unless that was changed since. */
    fun shows(prompt: String): Boolean {
        val said = unsure?.takeIf { it.isNotBlank() && it.trim() == prompt.trim() } ?: return false
        if (text.trim() == said.trim()) text = ""
        unsure = null
        return true
    }

    companion object {
        const val AGAIN_MS = 500L

        /** What is left of [now] without [said]. Nobody can write while it goes, so a word that is another is a keyboard's late mending. */
        fun rest(said: String, now: String): String {
            if (now == said) return ""
            val before = said.commonPrefixWith(now).length
            val after = minOf(said.commonSuffixWith(now).length, minOf(said.length, now.length) - before)
            if (before + after == said.length) return now.substring(before, now.length - after).trim()
            // From where the word began that is another now.
            val put = now.substring(said.take(before).indexOfLast { it.isWhitespace() } + 1, now.length - after).trim()
            return if (put.any { it.isWhitespace() }) put else ""
        }
    }
}
