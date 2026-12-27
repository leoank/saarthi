package me.leoank.saarthi

import android.content.Context
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.saarthi_core.InviteInfo
import uniffi.saarthi_core.JoinException
import uniffi.saarthi_core.JoinKind
import uniffi.saarthi_core.JoinLink
import uniffi.saarthi_core.deviceSecret
import uniffi.saarthi_core.hubName
import uniffi.saarthi_core.joinHub
import uniffi.saarthi_core.leaveTailnet
import uniffi.saarthi_core.lookAtInvite
import uniffi.saarthi_core.secretHash
import uniffi.saarthi_core.shownName

/** What this phone made for an invite that it asked to take, kept sealed until the hub has said that it has it: with this alone
 *  the same link is taken a second time, after an answer that was lost. */
class Asked(val code: String, val secret: String, val id: String, val tailnet: Boolean, val info: InviteInfo) {
    fun write(): String = JSONObject().put("code", code).put("secret", secret).put("id", id).put("tailnet", tailnet)
        .put("hub", info.hub).put("person", info.person).put("name", info.name).put("expires_ms", info.expiresMs).toString()

    companion object {
        fun read(json: String): Asked? = runCatching {
            val o = JSONObject(json)
            Asked(o.getString("code"), o.getString("secret"), o.getString("id"), o.getBoolean("tailnet"), InviteInfo(o.getString("hub"), o.getString("person"), o.getString("name"), o.getLong("expires_ms")))
        }.getOrNull()
    }
}

/** An invite's link that the app was opened with or that was pasted (ADR-0109). Any app or page can open one, so it does nothing by
 *  itself but ask the hub what it is; only the person's touch joins. It lives here and in no saved state of a screen. */
class Joining(
    /** The link as it came, to hand it on. */
    val text: String,
    val link: JoinLink,
    private val app: Context,
    private val scope: CoroutineScope,
    private val kept: () -> Asked?,
    private val keep: (Asked?) -> Unit,
    private val joined: (HubProfile) -> Unit,
) {
    sealed interface Step {
        /** The hub is on no network of the phone's, and the link has a key of its tailnet. Whoever made the link may have made that
         *  too, so the phone goes there only when the person says so. */
        data object Far : Step
        /** Asks the hub what the link is, over its [tailnet] when the person let it go there. */
        data class Looks(val tailnet: Boolean) : Step
        /** Waits for the person. [again]: it was asked before, and no answer came. [no]: what the hub had against the name. */
        data class Asks(val info: InviteInfo, val again: Boolean = false, val no: String? = null) : Step
        data class Joins(val info: InviteInfo, val sinceMs: Long = System.currentTimeMillis()) : Step
        data class Failed(val why: JoinException) : Step
        data object NotForPhones : Step
    }

    var step by mutableStateOf<Step>(Step.Looks(false))
        private set
    private val code = secretHash(link.code)
    /** As kept, or in place of it on a phone that cannot seal. */
    private var asked: Asked? = null
    // Of an attempt that got no answer it is the same one, with its identity on a tailnet.
    private var hub = HubProfile(name = "", address = link.hub, token = "").let { h -> before()?.let { h.copy(id = it.id) } ?: h }
    /** The person let this phone go on the link's tailnet. */
    private var goes = before()?.tailnet == true
    private var job: Job? = null

    /** The hub's address, as a person reads it. */
    val at: String get() = link.hub.substringAfter("://").trimEnd('/')

    init { look() }

    /** This phone asked for it, and no answer came: it may be in. */
    val open: Boolean get() = before() != null

    private fun before(): Asked? = (asked ?: kept())?.takeIf { it.code == code }

    private fun remember(it: Asked?) {
        asked = it
        keep(it)
    }

    fun look() {
        if (link.kind != JoinKind.DEVICE) { step = Step.NotForPhones; return }
        job?.cancel()
        job = scope.launch {
            step = Step.Looks(false)
            step = try {
                try {
                    Step.Asks(lookAtInvite(link, null))
                } catch (e: JoinException.Away) {
                    val key = link.tailnetKey ?: throw e
                    if (goes) {
                        step = Step.Looks(true)
                        hub = hub.copy(tailnetKey = key)
                        Step.Asks(lookAtInvite(link, hub.tailnetLogin(app)))
                    } else Step.Far
                }
            } catch (e: JoinException) {
                // It is spent, and that may have been this phone.
                val before = before()?.takeIf { e is JoinException.Over }
                if (before == null) Step.Failed(e) else Step.Asks(before.info, again = true)
            }
        }
    }

    /** The person lets this phone go on the link's tailnet to look. */
    fun goOn() {
        goes = true
        look()
    }

    /** Joins as [name], once the person has said so. */
    fun join(name: String) {
        val info = (step as? Step.Asks)?.info ?: return
        job?.cancel()
        job = scope.launch {
            step = Step.Joins(info)
            val asked = before() ?: Asked(code, deviceSecret(), hub.id, hub.viaTailnet, info).also(::remember)
            hub = hub.copy(tailnetKey = if (asked.tailnet) link.tailnetKey.orEmpty() else "")
            step = try {
                joinHub(link, if (hub.viaTailnet) hub.tailnetLogin(app) else null, name, asked.secret)
                joined(hub.copy(name = shownName(info.hub), person = shownName(info.person), token = asked.secret))
                remember(null)
                return@launch
            } catch (e: JoinException.Refused) {
                // Nothing was taken.
                remember(null)
                Step.Asks(info, no = e.message)
            } catch (e: JoinException) {
                Step.Failed(e)
            }
        }
    }

    /** The person leaves it: the invite is as good as it was. */
    fun leave() {
        job?.cancel()
        // An answer that is still out may come yet: then its tailnet identity is needed.
        if (goes && before()?.id != hub.id) scope.launch { leaveTailnet(hub.tailnetDir(app).path) }
    }

    companion object {
        /** What this phone is called at a hub that does not say it. */
        fun phoneName(): String = hubName(Build.MODEL).ifEmpty { "phone" }
    }
}
