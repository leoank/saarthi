package me.leoank.saarthi

import android.os.Trace

/** What of the app's own takes its time has its [name] in a trace, beside what Compose says of itself. */
inline fun <T> traced(name: String, what: () -> T): T {
    Trace.beginSection("saarthi: $name")
    try { return what() } finally { Trace.endSection() }
}
