package me.leoank.saarthi

import android.text.format.DateUtils
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import uniffi.saarthi_core.SessionInfo
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** The last path segment, which is how a session is named everywhere. */
fun SessionInfo.name(): String = cwd.trimEnd('/').substringAfterLast('/').ifEmpty { cwd.ifEmpty { "session" } }

/** What the session is about: the title Claude Code gave it or the person named it, else its
 *  folder (phase PHS-20261117-f22kxe item 3). */
fun SessionInfo.title(): String = title.ifBlank { name() }

/** The repository it works in, by its folder's name: a worktree's folder is often named after
 *  its branch (or is `main`), and then the repository is the folder above. */
fun SessionInfo.repo(): String = uniffi.saarthi_core.sessionRepo(cwd, gitBranch)

/** What it works on, as a row of the design has it: `repository:branch`, else its folder. */
fun SessionInfo.where(): String =
    if (gitBranch.isNotBlank() && gitBranch != "HEAD") "${repo()}:$gitBranch" else short(cwd)

fun relative(timeMs: Long): String {
    val now = System.currentTimeMillis()
    if (now - timeMs < DateUtils.MINUTE_IN_MILLIS) return "just now"
    return DateUtils.getRelativeTimeSpanString(timeMs, now, DateUtils.MINUTE_IN_MILLIS).toString()
}

/** How long ago, in a few letters: `now`, `26m`, `3h`, `5d`. */
fun shortAge(timeMs: Long): String {
    val minutes = (System.currentTimeMillis() - timeMs) / 60_000
    return when {
        minutes < 1 -> "now"
        minutes < 60 -> "${minutes}m"
        minutes < 48 * 60 -> "${minutes / 60}h"
        else -> "${minutes / 1440}d"
    }
}

private val clock: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm")
private val dayClock: DateTimeFormatter = DateTimeFormatter.ofPattern("EEE HH:mm")

fun clockTime(timeMs: Long): String = clock.format(Instant.ofEpochMilli(timeMs).atZone(ZoneId.systemDefault()))

/** "14:05" today, "Tue 14:05" on another day. */
fun whenLabel(timeMs: Long): String {
    val t = Instant.ofEpochMilli(timeMs).atZone(ZoneId.systemDefault())
    val today = Instant.now().atZone(ZoneId.systemDefault()).toLocalDate()
    return if (t.toLocalDate() == today) clock.format(t) else dayClock.format(t)
}

fun gigabytes(bytes: Double): String = "%.1f GB".format(bytes / 1_073_741_824.0)

fun thousands(n: ULong): String = when {
    n < 1000uL -> n.toString()
    n < 1_000_000uL -> "%.1fk".format(n.toDouble() / 1000.0)
    else -> "%.2fM".format(n.toDouble() / 1e6)
}

fun dollars(usd: Double): String = if (usd < 0.01) "$%.3f".format(usd) else "$%.2f".format(usd)

/** Whether monospace text (code, diffs, a tool's output) wraps at the screen's edge or
 *  scrolls sideways: one app-wide choice, toggled from the session screen and the
 *  full-screen view, remembered across launches. */
class Wrap(val on: Boolean, val toggle: () -> Unit)

val LocalWrap = compositionLocalOf { Wrap(false) {} }

/** Sideways scrolling for text that does not wrap. */
@Composable
fun Modifier.scrollUnlessWrapped(wrap: Boolean): Modifier {
    val state = rememberScrollState()
    return if (wrap) this else horizontalScroll(state)
}

/** How something is reached: over a tailnet, by the hub's name for it, or on none (ADR-0076). */
fun netLabel(tailnet: String): String = if (tailnet.isEmpty()) "plain tcp" else "over $tailnet"

/** A path with the home directory as `~`. */
fun short(path: String): String = path.replace(Regex("^/(Users|home)/[^/]+"), "~")
