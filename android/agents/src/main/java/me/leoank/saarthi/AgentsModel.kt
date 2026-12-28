package me.leoank.saarthi

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject
import uniffi.saarthi_core.ContextUsage
import uniffi.saarthi_core.CoreException
import uniffi.saarthi_core.DraftInfo
import uniffi.saarthi_core.FolderInfo
import uniffi.saarthi_core.HistoryItem
import uniffi.saarthi_core.Hub
import uniffi.saarthi_core.ModelInUse
import uniffi.saarthi_core.ModelTotals
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.OpenedListener
import uniffi.saarthi_core.OpenedSession
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.Photo
import uniffi.saarthi_core.PromptSent
import uniffi.saarthi_core.RefusedTurn
import uniffi.saarthi_core.QueuedPrompt
import uniffi.saarthi_core.SearchHit
import uniffi.saarthi_core.SendWhen
import uniffi.saarthi_core.SentPrompt
import uniffi.saarthi_core.SessionAbout
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.SessionsFilter
import uniffi.saarthi_core.StatsGroupInfo
import uniffi.saarthi_core.StatsInfo
import uniffi.saarthi_core.TaskOutput
import uniffi.saarthi_core.Unfollowed
import uniffi.saarthi_core.filterFromJson
import uniffi.saarthi_core.filterFromScope
import uniffi.saarthi_core.filterLauncher
import uniffi.saarthi_core.filterToJson
import uniffi.saarthi_core.modeWord
import uniffi.saarthi_core.SessionCounts
import uniffi.saarthi_core.SessionFilter
import uniffi.saarthi_core.ForkWith

/** A prompt the hub took from this phone, until the transcript echoes it. */
data class Sent(
    val text: String,
    val timeMs: Long,
    val note: String? = null,
    /** Photos sent with it, whose paths the node adds to the text (ADR-0071). */
    val photos: Int = 0,
)

/** How long a prompt waits in the bar for the hub to take it, the link's return included. */
private const val SEND_WAIT_MS = 45_000L

/** How long a session's stream outlives its last screen: a switch away and back, or a
 *  look at a notebook, finds it live (ADR-0076). */
private const val STREAM_LINGER_MS = 3 * 60_000L

/** Sessions kept open in memory at most; the oldest unseen one goes first. */
private const val OPEN_MOST = 8

/** How long an answer is shown as taken while the request still stands. */
private const val TAKEN_MS = 10_000L

/** A session opened on this phone: its conversation as streamed, what was sent from here
 *  and not yet echoed, its usage, and the paging of older lines. Several can be open at
 *  once, one per pane (ADR-0076); each streams while a screen shows it and a few minutes
 *  after. */
class OpenSession(val nodeId: String, val id: String, first: SessionInfo, internal val core: OpenedSession, /** The agent whose conversation it is; empty for the session's own. */ val agent: String = "") {
    /** What it is kept under. */
    internal val key = "${nodeId}_$id" + if (agent.isEmpty()) "" else "/$agent"
    /** The session's agents, those at work first and each after whoever started it (ADR-0104); of an agent's own conversation, that one. */
    var agents by mutableStateOf(core.agents())
        private set
    /** The session as last seen: from the watch while it runs, as opened once it ended. */
    var session by mutableStateOf(first)
        internal set
    /** Its conversation, kept in the core, which says what rows to show (ADR-0083). */
    val view = core.view().apply { setStretches(true) }
    /** The turn under way: since its prompt, and the output tokens since, when known (phase
     *  item 30). */
    fun working(): uniffi.saarthi_core.TurnProgress? = core.working()
    /** How many rows the view has, and a count of its changes: a screen asks for its rows
     *  again when this moves. */
    var rows by mutableIntStateOf(view.len().toInt())
        private set
    var version by mutableIntStateOf(0)
        private set
    /** Prompts sent from here that the transcript has not echoed yet, newest last. */
    val sending = mutableStateListOf<Sent>()
    /** Texts the transcript echoed after being sent from here: shown with two ticks. */
    val delivered = mutableStateListOf<String>()
    /** The token totals by model, from the daemon's count. */
    val usage = mutableStateListOf<ModelTotals>().apply { addAll(core.usage()) }
    /** Whether older items may come before what is loaded, and one page of them is coming
     *  (phase PHS-20261117-f22kxe item 9): a session opens with its last lines. */
    var olderMore by mutableStateOf(true)
        internal set
    var olderLoading by mutableStateOf(false)
        internal set
    /** Screens showing it now. */
    internal var shown = 0
    internal var linger: Job? = null
    /** When a screen last let it go, for which to drop first. */
    internal var seenMs = System.currentTimeMillis()

    /** How far it goes. */
    internal fun lastSeq(): ULong = view.len().let { n -> if (n == 0u) 0uL else view.rows(n - 1u, 1u).firstOrNull()?.item?.seq ?: 0uL }

    /** What people said in it after [seq] that has [words]. */
    internal fun said(words: String, seq: ULong): List<String> =
        view.find(words).filter { it.seq > seq }.mapNotNull { view.item(it.index) }.filter { it.role == uniffi.saarthi_core.Role.USER }.map { it.text }

    internal fun changed(rows: UInt) {
        this.rows = rows.toInt()
        version++
    }

    /** What the stream brought goes into the view, and the prompts it echoed are delivered. */
    internal fun applied() {
        changed(core.apply())
        agents = core.agents()
        val waiting = core.sending()
        if (waiting.size != sending.size) {
            sending.clear()
            sending.addAll(waiting.map { Sent(it.text, it.timeMs, it.note, it.photos.toInt()) })
        }
        core.delivered().drop(delivered.size).let { delivered.addAll(it) }
    }

    /** A prompt sent from here: one tick until the transcript has it. */
    internal fun sent(x: Sent) {
        core.expect(SentPrompt(x.text, x.timeMs, x.note, x.photos.toUInt()))
        sending.add(x)
    }
}

/** The Agents workspace (ADR-0077): the open sessions and their streams, prompts and photos
 *  on their way, the queues, models and context of each, history and search, and Home's
 *  and the session screen's preferences. */
class AgentsModel(val conn: Connection) {
    private val prefs = conn.prefs
    private val jobs = conn.scope

    /** Monospace text wraps instead of scrolling sideways. */
    var wrap by mutableStateOf(prefs.getBoolean("wrap", false))
        private set

    fun toggleWrap() {
        wrap = !wrap
        prefs.edit().putBoolean("wrap", wrap).apply()
    }

    /** What the sessions' work belongs to. */
    val projects = Projects(conn)

    /** What Home and History show, remembered across launches (phase PHS-20261126-f3e51h
     *  item 6; Home's old machine-or-repository scope carries over). */
    var filter by mutableStateOf(
        prefs.getString("filter", null)?.let { filterFromJson(it) }
            ?: filterFromScope(prefs.getString("scope", "")!!),
    )
        private set

    fun changeFilter(to: SessionsFilter) {
        filter = to
        prefs.edit().putString("filter", filterToJson(to)).apply()
    }

    /** The filter's launcher as the hub names it: `you` is this phone's own name. */
    fun launchedBy(): String = filterLauncher(filter, conn.you)

    /** How many sessions the hub has for this filter, and how many with another choice in it, over all it knows. Null until it has
     *  said, and of a hub before 0.32, which does not count: then no number is shown. */
    var counts by mutableStateOf<SessionCounts?>(null)
        private set
    private var counting = 0

    /** Asks for them again, by the labels that a filter here can have. */
    fun count() {
        val f = filter
        val mine = ++counting
        val keys = (listOf(PROJECT) + f.labels.keys + (conn.sessions + history.map { it.session }).flatMap { it.labels.keys }.distinct().sorted()).distinct().take(16)
        conn.withHubQuietly { h ->
            val said = runCatching { h.countSessions(f.nodeId, "", null, SessionFilter(launchedBy(), f.labels), keys) }.getOrNull()
            // What was asked for before is of another filter by now.
            if (mine == counting) counts = said
        }
    }

    /** Whether Home shows a session (null: a request whose session this phone does not
     *  know, kept unless the filter needs the session to say). */
    fun inScope(nodeId: String, s: SessionInfo?): Boolean {
        val f = filter
        if (f.nodeId.isNotEmpty() && nodeId != f.nodeId) return false
        if (s == null) return f.repo.isEmpty() && f.launcher.isEmpty() && f.labels.isEmpty()
        return f.matches(s, conn.you)
    }

    /** The hub's side of the filter, for the history and search; null while it names this
     *  phone and the hub has not said its name, when nothing can pass. */
    private fun hubFilter(): uniffi.saarthi_core.SessionFilter? =
        launchedBy().takeIf { it.isNotEmpty() || filter.launcher.isEmpty() }
            ?.let { uniffi.saarthi_core.SessionFilter(it, filter.labels) }

    /** Steps stand open between what Claude says, instead of folded a stretch at a time. */
    var openTurns by mutableStateOf(prefs.getBoolean("open_turns", false))
        private set

    fun toggleOpenTurns() {
        openTurns = !openTurns
        prefs.edit().putBoolean("open_turns", openTurns).apply()
        for (v in open.values) v.changed(v.view.setOpenAll(openTurns))
    }

    /** Unfolded, a session's steps stand beside its conversation, until the person hides them. */
    var stepsBeside by mutableStateOf(prefs.getBoolean("steps_beside", true))
        private set

    fun showStepsBeside(on: Boolean) {
        stepsBeside = on
        prefs.edit().putBoolean("steps_beside", on).apply()
    }

    /** Turns the person opened or folded by hand, by session and the turn's first item,
     *  while the app runs; the rest follow [openTurns]. */
    private val turnsOpened = mutableStateMapOf<String, Boolean>()

    fun turnOpen(s: SessionInfo, turn: ULong): Boolean? = turnsOpened["${s.nodeId}/${s.id}/$turn"]

    fun setTurnOpen(v: OpenSession, turn: ULong, open: Boolean) {
        if (v.agent.isEmpty()) turnsOpened["${v.nodeId}/${v.id}/$turn"] = open
        v.changed(v.view.setOpen(turn, open))
    }

    /** Opens or folds a line of like steps, by its first one. */
    fun openLike(v: OpenSession, first: String, open: Boolean) = v.changed(v.view.setLikeOpen(first, open))

    /** Opens what an item is folded in. */
    fun reveal(v: OpenSession, item: UInt) = v.changed(v.view.reveal(item))

    /** What stands on each session's line, by "node/session"; "/" is the new-session form's. Kept across screens and launches,
     *  with what the hub was last heard to have of it. */
    private val drafts = HashMap<String, Draft>()
    private val keptDrafts = runCatching { JSONObject(prefs.getString("drafts", "{}")!!) }.getOrDefault(JSONObject())
    private val draftWaits = HashMap<String, Job>()

    fun draft(nodeId: String, sessionId: String): Draft = drafts.getOrPut("$nodeId/$sessionId") {
        when (val k = keptDrafts.opt("$nodeId/$sessionId")) {
            is JSONObject -> Draft(k.optString("text"), k.optString("agreed"), k.optLong("at"))
            // As an older app kept it.
            is String -> Draft(k)
            else -> Draft()
        }
    }

    /** Keeps what is typed: on the phone at once, on the hub once typing pauses, for every
     *  other client of the session (phase PHS-20261214-rk9bm8 item 7). */
    fun type(nodeId: String, sessionId: String, text: String) {
        draft(nodeId, sessionId).typed(text, System.currentTimeMillis())
        keep(nodeId, sessionId)
    }

    /** [said] went as something else than a prompt of [send]'s: an answer, or what a session was begun with. */
    fun draftTaken(nodeId: String, sessionId: String, said: String) {
        draft(nodeId, sessionId).taken(said, System.currentTimeMillis())
        keep(nodeId, sessionId)
    }

    /** Writes a line down here, and on the hub in a while if it does not have it. */
    private fun keep(nodeId: String, sessionId: String) {
        val key = "$nodeId/$sessionId"
        val d = drafts[key] ?: return
        if (d.text.isEmpty() && d.agreed.isNullOrEmpty()) keptDrafts.remove(key)
        else keptDrafts.put(key, JSONObject().put("text", d.text).put("agreed", d.agreed.orEmpty()).put("at", d.at))
        prefs.edit().putString("drafts", keptDrafts.toString()).apply()
        draftWaits.remove(key)?.cancel()
        if (d.unsaved) draftWaits[key] = conn.scope.launch {
            delay(600)
            saveDraft(nodeId, sessionId)
        }
    }

    /** One save at a time: what was typed, or sent, while one was on its way follows it, so that the hub has the last word last. */
    private fun saveDraft(nodeId: String, sessionId: String) {
        val h = conn.connection ?: return
        val d = draft(nodeId, sessionId)
        val text = d.save() ?: return
        conn.scope.launch {
            val got = runCatching { withTimeoutOrNull(SEND_WAIT_MS) { h.setDraft(sessionId, text) } }.getOrNull()
            d.saved(got?.updatedMs)
            // Without an answer it is tried again when the link is back.
            if (got != null) keep(nodeId, sessionId)
        }
    }

    /** What the hub has for a session or the new-session form ("", ""), as it said by itself or was asked. */
    private fun heard(i: DraftInfo, asked: Long? = null) {
        val d = draft(i.nodeId, i.sessionId)
        // One that went while nothing was heard has no time: it is as if it was asked for now.
        d.heard(i.text, i.updatedMs, asked ?: if (i.updatedMs == 0L) d.at else -1)
        if (d.text.isEmpty()) notSent.remove("${i.nodeId}/${i.sessionId}")
        keep(i.nodeId, i.sessionId)
    }

    fun loadDraft(nodeId: String, sessionId: String) = conn.withHubQuietly {
        val at = draft(nodeId, sessionId).at
        heard(it.getDraft(sessionId).copy(nodeId = nodeId, sessionId = sessionId), at)
    }

    /** The sessions open on this phone, by "node_session". */
    private val open = mutableStateMapOf<String, OpenSession>()
    /** What was seen of each session, kept on disk between runs by the core, so opening a
     *  session shows it at once and the stream resumes after the last item instead of
     *  replaying everything (phase 1.5 item 14). */
    private val cacheDir = File(conn.app.filesDir, "sessions").apply { mkdirs() }

    /** A prompt on its way to the hub, by "node/session": it stays in the bar, and the bar
     *  takes no other, until the hub has it (phase PHS-20261117-f22kxe item 6). */
    val outgoing = mutableStateMapOf<String, String>()

    /** Why a session's last prompt was not taken, by "node/session", shown over its bar. */
    val notSent = mutableStateMapOf<String, String>()

    /** How full each spawned session's context was after its last turn, while the app runs. */
    private val contexts = mutableStateMapOf<String, ContextUsage>()
    fun contextOf(s: SessionInfo): ContextUsage? = contexts[key(s)]

    /** What the hub holds of the session *About this session* shows, once it has come. */
    var about by mutableStateOf<SessionAbout?>(null)
        private set

    fun loadAbout(s: SessionInfo) {
        about = null
        conn.withHub { about = it.sessionAbout(s.id) }
    }

    /** The Statistics screen's numbers (ADR-0088), as last asked for. */
    var stats by mutableStateOf<StatsInfo?>(null)
        private set
    var statsLoading by mutableStateOf(false)
        private set

    /** Usage and time over the last `days` (0: all), grouped `by` (`label:project`, `account`,
     *  `model`, `node`, `directory`). */
    fun loadStats(by: String, days: Long) {
        statsLoading = true
        conn.withHub {
            try {
                val since = if (days == 0L) 0L else System.currentTimeMillis() - days * 86_400_000L
                stats = it.stats(since, by, emptyMap())
            } finally {
                statsLoading = false
            }
        }
    }

    /** Each session's tokens by the accounts that served it (phase item 21), keyed
     *  `node/session`, as last asked for. */
    val usageByAccount = androidx.compose.runtime.mutableStateMapOf<String, List<StatsGroupInfo>>()

    /** Asks the hub for a session's usage by account; an older hub, or none, leaves it out. */
    fun loadUsageByAccount(nodeId: String, sessionId: String) {
        conn.withHubQuietly { usageByAccount["$nodeId/$sessionId"] = it.sessionUsage(sessionId).groups }
    }

    /** Sets and removes a session's labels (ADR-0088): `key=value` words set, `-key` words
     *  remove; false, said, for a word that is neither. */
    fun setLabels(s: SessionInfo, text: String): Boolean {
        val set = mutableMapOf<String, String>()
        val remove = mutableListOf<String>()
        for (w in text.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }) {
            when {
                w.startsWith("-") -> remove += w.drop(1)
                '=' in w -> set[w.substringBefore('=')] = w.substringAfter('=')
                else -> {
                    conn.say("\"$w\": key=value sets a label, -key takes it off")
                    return false
                }
            }
        }
        if (set.isEmpty() && remove.isEmpty()) return true
        conn.withHub { it.setLabels(listOf(s.id), set, remove); conn.say("Labels set") }
        return true
    }

    /** Each session's model and effort as its transcript last said, or as just switched to. */
    private val models = mutableStateMapOf<String, ModelInUse>()
    fun modelOf(s: SessionInfo): ModelInUse? = models[key(s)]

    /** Switches a session's model and effort (phase PHS-20261117-f22kxe item 18); shown at
     *  once, and corrected by the session's next reply. */
    fun setModel(s: SessionInfo, model: String, effort: String) = conn.withHub {
        it.setModel(s.id, model, effort)
        val was = models[key(s)]
        models[key(s)] = ModelInUse(
            label = model.ifEmpty { null }?.replaceFirstChar { c -> c.uppercase() } ?: was?.label.orEmpty(),
            effort = effort.ifEmpty { was?.effort.orEmpty() },
        )
    }

    /** The prompts the node holds for each session until it is next idle, as it last said. */
    private val queues = mutableStateMapOf<String, List<QueuedPrompt>>()
    fun queueOf(s: SessionInfo): List<QueuedPrompt> = queues[key(s)].orEmpty()

    /** The earlier sessions loaded so far, of any project (ADR-0036). */
    val history = mutableStateListOf<HistoryItem>()

    /** What the last search found (ADR-0063), for the query in [searched]. */
    val searchHits = mutableStateListOf<SearchHit>()
    var searched by mutableStateOf("")
        private set
    var searching by mutableStateOf(false)
        private set
    private var searchJob: Job? = null

    /** Searches every session's titles and transcripts; a newer query replaces an older one. */
    fun search(query: String, nodeId: String) {
        searchJob?.cancel()
        if (query.isBlank()) {
            searchHits.clear()
            searched = ""
            return
        }
        searchJob = jobs.launch {
            val h = conn.connection ?: return@launch
            searching = true
            try {
                val hits = hubFilter()?.let { h.search(query, nodeId, it) }.orEmpty()
                searchHits.clear()
                searchHits.addAll(hits)
                searched = query
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                conn.say(conn.describe(e))
            } finally {
                searching = false
            }
        }
    }

    fun pendingFor(s: SessionInfo): List<PendingInfo> = conn.pending.filter { it.sessionId == s.id && it.nodeId == s.nodeId }

    /** What was begun to be answered, by the request, or by the session for a question only its transcript has. */
    private val replies = mutableStateMapOf<String, Reply>().apply {
        val kept = runCatching { JSONObject(prefs.getString("replies", "{}")!!) }.getOrDefault(JSONObject())
        for (id in kept.keys()) put(id, Reply(kept.getJSONObject(id)))
    }
    fun reply(id: String): Reply = replies[id] ?: Reply().also { replies[id] = it }

    /** Requests answered here that the hub has not closed yet: they are shown as taken, and cannot be
     *  answered again unless it did not go through. */
    private val taken = mutableStateMapOf<String, Unit>()
    fun taken(p: PendingInfo): Boolean = p.id in taken

    // The card leaving is the confirmation.
    private fun settle(p: PendingInfo, sent: () -> Unit = {}, call: suspend (Hub) -> Unit) {
        if (p.id in taken) return
        taken[p.id] = Unit
        // The hub closes it with the next word of the watch. If that never comes, or the call hangs, it is asked again.
        jobs.launch { delay(TAKEN_MS); taken.remove(p.id) }
        conn.withHub({ through -> if (through) sent() else taken.remove(p.id) }) { call(it) }
    }

    fun allow(p: PendingInfo) = settle(p) { it.allow(p.id) }
    fun deny(p: PendingInfo, message: String) = settle(p) { it.deny(p.id, message) }
    fun answer(p: PendingInfo, answers: Map<String, List<String>>, sent: () -> Unit = {}) {
        settle(p, sent) { it.answer(p.id, answers) }
    }

    /** Answers a session's open question that the hub does not hold (phase item 27): the node
     *  types it into Claude Code's dialog at a saarthi run terminal. */
    fun answerQuestion(s: SessionInfo, answers: Map<String, List<String>>) {
        conn.withHub { it.answerQuestion(s.id, answers) }
    }

    /** While Claude works the node holds the prompt until the turn ends, in the session's
     *  queue (phase PHS-20261117-f22kxe item 7); an older node delivers it at once. */
    fun prompt(s: SessionInfo, text: String) {
        val photos = photosOf(s)
        send(s, text, { this.photos.remove(key(s)); keepSent(s, photos) }, photos.size) { h, id ->
            h.prompt(s.id, text, if (s.busy) SendWhen.QUEUED else SendWhen.NOW, photos.map { p -> Photo(p.name, p.bytes) }, id)
        }
    }

    /** Where this phone keeps copies of the photos it sent to session [s], by the name the
     *  node saves each under, so its prompts can show them (ADR-0071). */
    fun photoDir(s: SessionInfo): File = File(conn.app.filesDir, "photos/" + key(s))

    private fun keepSent(s: SessionInfo, photos: List<Attached>) {
        if (photos.isEmpty()) return
        val dir = photoDir(s)
        jobs.launch(Dispatchers.IO) {
            runCatching {
                dir.mkdirs()
                for (p in photos) File(dir, savedName(p.name)).writeBytes(p.bytes)
            }
        }
    }

    /** Photos put in a session's prompt and not yet sent (ADR-0071), kept as the draft is. */
    private val photos = mutableStateMapOf<String, List<Attached>>()
    fun photosOf(s: SessionInfo): List<Attached> = photos[key(s)].orEmpty()
    fun attach(s: SessionInfo, more: List<Attached>) {
        val all = photosOf(s) + more
        if (all.sumOf { it.bytes.size } > PHOTOS_MOST_BYTES) conn.say("Too many photos for one prompt · send these first")
        else photos[key(s)] = all
    }
    /** Photos picked, read and shrunk here and not by the screen, which may be gone before they are. */
    fun attachFrom(s: SessionInfo, uris: List<android.net.Uri>) {
        jobs.launch { attach(s, uris.mapNotNull { attach(conn.app, it) }) }
    }
    fun detach(s: SessionInfo, photo: Attached) {
        photos[key(s)] = photosOf(s) - photo
    }
    /** Whether a prompt to it is still on its way to the hub, which takes one at a time. */
    fun outgoing(s: SessionInfo): Boolean = "${s.nodeId}/${s.id}" in outgoing

    /** Stops the turn, and puts what is on the line after it where that can go. */
    fun interrupt(s: SessionInfo, text: String) {
        when (interrupts(text, photosOf(s).size, outgoing(s))) {
            Interrupts.Alone -> conn.withHub {
                val going = outgoing(s)
                it.interrupt(s.id)
                conn.say(if (going) "Interrupted. Your prompt is still on its way." else "Interrupted")
            }
            Interrupts.WithWords -> send(s, text.trim()) { h, id -> h.prompt(s.id, text.trim(), SendWhen.AFTER_INTERRUPT, emptyList(), id) }
            Interrupts.ThenPrompt -> {
                conn.withHub { it.interrupt(s.id); conn.say("Interrupted") }
                prompt(s, text.trim())
            }
        }
    }

    /** Deletes an ended session from the hub for good (ADR-0065); [done] once it is gone. */
    fun deleteSession(s: SessionInfo, done: () -> Unit = {}) = conn.withHub {
        it.deleteSession(s.id)
        history.removeAll { h -> h.session.nodeId == s.nodeId && h.session.id == s.id }
        searchHits.removeAll { h -> h.session.nodeId == s.nodeId && h.session.id == s.id }
        open.remove(key(s))?.let { v -> v.core.stop(); v.linger?.cancel() }
        File(cacheDir, key(s) + ".json").delete()
        photoDir(s).deleteRecursively()
        conn.say("Deleted")
        done()
    }

    /** A queued prompt handed to Claude now, which takes it at its next step, or dropped.
     *  Sent, it shows with one tick until the transcript has it: the step Claude is in can
     *  run for minutes (a long build), and without it nothing would show it went. */
    fun unqueue(s: SessionInfo, q: QueuedPrompt, send: Boolean) = conn.withHub {
        val there = it.unqueue(s.id, q.id, send)
        if (!there) conn.say("It was no longer queued")
        else if (send) open[key(s)]?.sent(Sent(q.text, System.currentTimeMillis(), "Sent · Claude takes it after the step it is in"))
    }

    /** A prompt stays in the bar until the hub takes it, waiting out a reconnect for up to
     *  [SEND_WAIT_MS]; then it shows with one tick, and the transcript's echo turns it into
     *  the real turn with two. A failure or no answer leaves it in the bar with the reason; sent again as it is,
     *  it goes by the same id, by which the hub takes it once. */
    private fun send(s: SessionInfo, text: String, sent: () -> Unit = {}, photos: Int = 0, call: suspend (Hub, String) -> PromptSent) {
        val key = "${s.nodeId}/${s.id}"
        if (key in outgoing) {
            conn.say("Another prompt is still on its way: this one stays on the line")
            return
        }
        if (conn.demo != null) {
            notSent[key] = "The demo sends nothing · add a hub in Settings to prompt real sessions"
            return
        }
        outgoing[key] = text
        val d = draft(s.nodeId, s.id)
        val said = d.text
        val id = d.goes()
        draftWaits.remove(key)?.cancel()
        // Whether it arrived is seen in the session, if the hub does not say: by a prompt that was not there before.
        arrives[key] = Arrives(open[key(s)]?.lastSeq() ?: 0uL, photos > 0, sent)
        notSent.remove(key)
        jobs.launch {
            var called = false
            val outcome: Result<PromptSent>? = withTimeoutOrNull(SEND_WAIT_MS) {
                snapshotFlow { conn.link }.first { it == Link.Connected || it == Link.Disconnected }
                val h = conn.connection ?: return@withTimeoutOrNull Result.failure(IllegalStateException("not connected to the hub"))
                called = true
                try {
                    Result.success(call(h, id))
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Result.failure(e)
                }
            }
            outgoing.remove(key)
            val error = outcome?.exceptionOrNull()
            if (outcome?.isSuccess != true) d.failed()
            when {
                outcome == null && called || error is CoreException.Unsure -> notSent[key] = "${error?.let { conn.describe(it as Exception) } ?: "No answer from the hub in 45 s"} · if it arrived, it goes from here once the session shows it"
                outcome == null -> notSent[key] = "Not sent · no connection to the hub for 45 s"
                error != null -> notSent[key] = "Not sent · ${if (error is Exception) conn.describe(error) else error.toString()}"
                else -> {
                    val r = outcome.getOrThrow()
                    // A queued prompt shows in the queue above the bar, not as sent.
                    // Nor one that the session shows already, as when its answer came late.
                    val v = open[key(s)]?.takeIf { v -> v.said(text, arrives[key]?.after ?: 0uL).none { it.startsWith(text) } }
                    if (!r.queued) v?.sent(Sent(text, System.currentTimeMillis(), r.note.ifEmpty { null }, photos))
                    d.taken(said, System.currentTimeMillis())
                    sent()
                }
            }
            open[key(s)]?.let(::arrived)
            keep(s.nodeId, s.id)
        }
    }

    /** The turns refused at a quota that went on from here, by the session and when they ended. */
    private val again = mutableStateMapOf<String, Long>()

    /** A session's last turn if it was refused at a quota, till it goes on. */
    fun refused(s: SessionInfo): RefusedTurn? = s.refused?.takeIf { !s.busy && s.endedMs == null && again[key(s)] != it.endedMs }

    /** Sends a refused turn's [prompt] again: once its quota is raised to [most], or under another [account], else as things are.
     *  The core sends nothing when that did not go through, and a turn's prompt once, however often it is asked for. */
    fun sendAgain(s: SessionInfo, prompt: String, most: Double? = null, account: String? = null, done: (Boolean) -> Unit = {}) {
        val turn = refused(s) ?: return done(false)
        again[key(s)] = turn.endedMs
        conn.withHub({ through ->
            if (!through) again.remove(key(s))
            conn.loadAccounts()
            done(through)
        }) { h ->
            val r = h.sendAgain(s.id, turn, prompt, most, account)
            open[key(s)]?.sent(Sent(prompt, System.currentTimeMillis(), r.note.ifEmpty { null }))
        }
    }

    /** How far a session went when a prompt was sent to it, and what to do once that has arrived. */
    private class Arrives(val after: ULong, val photos: Boolean, val then: () -> Unit)
    private val arrives = HashMap<String, Arrives>()

    /** A prompt of which no answer came leaves the line when the session shows it, or its queue. */
    private fun arrived(v: OpenSession) {
        if (v.agent.isNotEmpty()) return
        val key = "${v.nodeId}/${v.id}"
        val d = drafts[key] ?: return
        val words = d.unsure?.trim()?.ifEmpty { null } ?: return
        val a = arrives[key] ?: return
        val shown = v.said(words, a.after) + queues[key(v.session)].orEmpty().map { it.text }
        // The node writes where the photos are after the words.
        if (shown.none { d.shows(if (a.photos && it.startsWith(words)) words else it) }) return
        notSent.remove(key)
        a.then()
        keep(v.nodeId, v.id)
    }

    fun kill(s: SessionInfo) = conn.withHub { it.kill(s.id); conn.say("Killed") }

    /** Switches a session's permission mode (phase PHS-20261209-gmam6v item 18): a spawned one
     *  at once, one under `saarthi run` by Shift+Tab at its terminal; its next hook confirms. */
    fun setPermissionMode(s: SessionInfo, mode: String) = conn.withHub {
        conn.done(it.setPermissionMode(s.id, mode), "Mode: ${modeWord(mode)}")
    }

    /** Moves a session to another of the hub's Claude accounts (ADR-0086): a running one from
     *  its next request, an ended one from its next resume. */
    fun switchAccount(s: SessionInfo, name: String) = conn.withHub {
        conn.done(it.switchAccount(s.id, name), "Account: $name")
    }

    /** What a background shell wrote, as last fetched for the shells' sheet; null while it
     *  comes (phase PHS-20261209-gmam6v item 17). */
    var taskOutput by mutableStateOf<TaskOutput?>(null)
        private set

    /** What a background shell wrote; `again` keeps what is shown until the new answer comes,
     *  for a running shell followed as it writes. */
    fun loadTaskOutput(s: SessionInfo, taskId: String, again: Boolean = false) {
        if (!again) taskOutput = null
        conn.withHub { taskOutput = it.taskOutput(s.id, taskId) }
    }

    /** Stops a background shell: a spawned session's at once, another's by asking Claude to. */
    fun stopTask(s: SessionInfo, taskId: String) = conn.withHub {
        conn.done(it.stopTask(s.id, taskId), "Stopping it")
    }

    /** Whether a finished session can be resumed: its harness can, its node is online and its
     *  directory is under one of the node's spawn roots. */
    fun resumable(s: SessionInfo): Boolean =
        s.caps.resume && conn.node(s.nodeId)?.let { n -> n.connected && n.spawnRoots.any { s.cwd == it || s.cwd.startsWith("$it/") } } ?: false

    /** What the folders of what is shown would have a session run, as their machines last said (ADR-0114). */
    val looked = mutableStateMapOf<FolderAt, Looked>()
    /** Those that ran when their folder was trusted from here, with what they went without: they do until they are begun anew. */
    private val trusted = mutableStateMapOf<String, Unfollowed>()

    fun isTrusted(s: SessionInfo): Boolean = s.unfollowed != null && trusted[s.id] == s.unfollowed

    /** Asks what a folder would run; what was heard before stands until the answer comes. */
    fun lookAt(at: FolderAt) {
        if (conn.node(at.nodeId)?.mayTrust != true) return
        conn.withHubQuietly {
            looked[at] = try {
                Looked(it.lookAtFolder(at.nodeId, at.cwd, at.harness))
            } catch (e: CoreException) {
                Looked(null, conn.describe(e))
            }
        }
    }

    /** Trusts [f] as it was shown, or with none no more. When it is another by now, that is shown and nothing was trusted. */
    fun trust(at: FolderAt, f: FolderInfo?, done: () -> Unit) = conn.withHub {
        val r = it.trustFolder(at.nodeId, at.cwd, at.harness, f?.seen.orEmpty())
        looked[at] = Looked(r.folder, moved = r.moved)
        if (r.moved) return@withHub
        for (s in conn.sessions) if (s.nodeId == at.nodeId && s.unfollowed?.folder == r.folder.folder) {
            if (f == null) trusted.remove(s.id) else trusted[s.id] = s.unfollowed!!
        }
        done()
    }

    /** Ends a session and goes on with it, so that it follows what was trusted. */
    fun anew(s: SessionInfo) = conn.withHub {
        it.kill(s.id)
        // Its machine says when it is over.
        withTimeoutOrNull(15_000) { while (conn.session(s.nodeId, s.id) != null) delay(200) }
        resume(s, "")
    }

    /** Continues a finished session in place (ADR-0036); its screen turns live when the
     *  watch reports it running. A blank prompt resumes it idle. */
    /** [forked]: the new session's id, when the node's copy and the hub's had diverged and
     *  the hub's resumed as a new session (ADR-0066). */
    fun resume(s: SessionInfo, prompt: String, taken: (Boolean) -> Unit = {}, forked: (String) -> Unit = {}) = conn.withHub(taken) {
        // Under the token the session last ran under.
        trusted.remove(s.id)
        val r = conn.once("resume\n${s.id}\n${prompt.trim()}") { id -> it.resume(s.id, prompt.trim(), "", null, id) }
        conn.done(r.note, "Resumed")
        if (r.sessionId.isNotEmpty()) forked(r.sessionId)
    }

    /** Forks a session onto a node, this or another, in a directory there (ADR-0087): a new
     *  session from the hub's copy of its conversation, with its paths moved and its project
     *  memory carried; `token` null for the account it last ran under. */
    fun fork(s: SessionInfo, toNodeId: String, cwd: String, prompt: String, model: String, create: Boolean, token: String?, labels: Map<String, String>, taken: (Boolean) -> Unit, opened: (String) -> Unit) =
        conn.withHub(taken) {
            val r = it.fork(ForkWith(s.id, toNodeId, cwd.trim(), create, prompt.trim(), model, token, labels))
            conn.done(r.note, "Forked")
            opened(r.sessionId)
        }

    /** Directories to offer for a new session on a node: its spawn roots, then where its
     *  live sessions under them run. */
    fun spawnDirs(node: NodeInfo): List<String> =
        (node.spawnRoots + conn.sessions.filter { it.nodeId == node.id }.map { it.cwd }
            .filter { cwd -> node.spawnRoots.any { cwd.startsWith(it) } }).distinct()

    /** A session opened on this phone, or null. */
    fun opened(nodeId: String, id: String): OpenSession? = open["${nodeId}_$id"]

    /** Opens a session: what the cache has at once; the stream starts when a screen shows
     *  it ([shown]). Opening one already open keeps what it has. */
    fun open(s: SessionInfo): OpenSession {
        open[key(s)]?.let { v -> v.session = s; return v }
        val v = OpenSession(s.nodeId, s.id, s, OpenedSession(s.id, openTurns, File(cacheDir, key(s) + ".json").path))
        // The turns opened or folded by hand while the app runs.
        val prefix = "${s.nodeId}/${s.id}/"
        for ((k, o) in turnsOpened) if (k.startsWith(prefix)) v.changed(v.view.setOpen(k.removePrefix(prefix).toULong(), o))
        conn.demo?.let { d ->
            v.changed(v.core.show(d.items, d.usage))
            v.usage.clear()
            v.usage.addAll(d.usage)
            v.olderMore = false
        }
        return kept(v)
    }

    /** The conversation of an agent of [v]'s, which is read and not written to (ADR-0104). */
    fun openAgent(v: OpenSession, agent: String): OpenSession =
        open["${v.key}/$agent"] ?: kept(OpenSession(v.nodeId, v.id, v.session, OpenedSession.ofAgent(v.id, agent, openTurns), agent))

    private fun kept(v: OpenSession): OpenSession {
        open[v.key] = v
        // Too many open: the one longest unseen goes, its cache kept.
        if (open.size > OPEN_MOST) open.values.filter { it.shown == 0 && it !== v }.minByOrNull { it.seenMs }?.let { drop(it) }
        return v
    }

    /** A screen shows [v]: its stream runs. */
    fun shown(v: OpenSession) {
        v.shown++
        v.linger?.cancel()
        v.linger = null
        if (!v.core.streaming() && conn.demo == null) conn.withHub { if (!v.core.streaming()) startStream(it, v) }
    }

    /** A screen no longer shows [v]: its stream stays a few minutes for a quick return. */
    fun hidden(v: OpenSession) {
        v.shown = (v.shown - 1).coerceAtLeast(0)
        v.seenMs = System.currentTimeMillis()
        persist(v)
        if (v.shown > 0) return
        v.linger?.cancel()
        v.linger = jobs.launch {
            delay(STREAM_LINGER_MS)
            if (v.shown == 0) v.core.stop()
        }
    }

    /** Closes a session for good on this phone: its stream ends, its cache stays. */
    fun close(v: OpenSession) {
        if (v.shown > 0) return
        drop(v)
    }

    private fun drop(v: OpenSession) {
        v.linger?.cancel()
        v.core.stop()
        persist(v)
        open.remove(v.key)
    }

    /** Brings in the page before what is loaded, at the top of the conversation. */
    fun loadOlder(v: OpenSession) {
        if (v.olderLoading || !v.olderMore) return
        v.olderLoading = true
        jobs.launch {
            try {
                val h = conn.connection ?: return@launch
                if (v.core.loadOlder(h)) v.applied()
                v.olderMore = v.core.olderMore()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                conn.say(conn.describe(e))
            } finally {
                v.olderLoading = false
            }
        }
    }

    private fun key(s: SessionInfo) = "${s.nodeId}_${s.id}"

    private suspend fun startStream(h: Hub, v: OpenSession) {
        val k = v.key
        v.core.start(h, object : OpenedListener {
            override fun onChanged() = conn.onMain { v.applied(); arrived(v) }
            override fun onContext(context: ContextUsage) = conn.onMain { contexts[k] = context }
            override fun onQueue(queued: List<QueuedPrompt>) = conn.onMain { queues[k] = queued; arrived(v) }
            override fun onModel(model: ModelInUse) = conn.onMain { models[k] = model }
            override fun onUsage(totals: List<ModelTotals>) = conn.onMain {
                v.usage.clear()
                v.usage.addAll(totals)
            }
            override fun onError(message: String) = conn.onMain { if (v.shown > 0) conn.say("Conversation stream ended: $message") }
        })
    }

    private fun persist(v: OpenSession) {
        jobs.launch(Dispatchers.IO) { runCatching { v.core.save() } }
    }

    /** Writes every open session's cache before the app's state goes. */
    fun closeAll() {
        for (v in open.values) {
            v.core.stop()
            runCatching { v.core.save() }
        }
    }

    init {
        conn.waiting = { outgoing.isNotEmpty() }
        conn.onDraft = ::heard
        // What was typed without a link, or saved without an answer.
        conn.onConnected { for ((k, d) in drafts.toMap()) if (d.unsaved) keep(k.substringBefore('/'), k.substringAfter('/')) }
        // Those opened before there was a link; a stream that runs goes on by itself.
        conn.onConnected { h -> open.values.filter { it.shown > 0 && !it.core.streaming() }.forEach { startStream(h, it) } }
        conn.onDropped {
            open.values.forEach { it.core.stop(); persist(it) }
            open.clear()
        }
        jobs.launch {
            snapshotFlow { (conn.link == Link.Connected) to conn.pending.map { it.id } }.collect { (told, ids) ->
                taken.keys.filter { it !in ids }.forEach { taken.remove(it) }
                // A draft of an answer goes with its request, once the hub has told which there are; those kept by a session
                // have a slash.
                if (told) replies.keys.filter { it !in ids && '/' !in it }.forEach { replies.remove(it) }
            }
        }
        jobs.launch {
            snapshotFlow { JSONObject().apply { for ((id, r) in replies) if ('/' !in id) r.kept()?.let { put(id, it) } }.toString() }.collectLatest {
                delay(300)
                prefs.edit().putString("replies", it).apply()
            }
        }
        // The watch keeps an open session's row current while it runs.
        jobs.launch {
            snapshotFlow { conn.sessions.toList() }.collect { list ->
                for (v in open.values) list.firstOrNull { it.nodeId == v.nodeId && it.id == v.id }?.let { v.session = it }
            }
        }
    }
}
