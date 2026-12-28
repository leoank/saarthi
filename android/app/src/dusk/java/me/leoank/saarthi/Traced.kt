package me.leoank.saarthi

import android.content.ContentProvider
import android.content.ContentValues
import android.net.Uri
import android.os.Trace
import androidx.compose.runtime.Composer
import androidx.compose.runtime.CompositionTracer
import androidx.compose.runtime.InternalComposeTracingApi

/** Names in a trace what Compose makes, each part by its own name. In the build that is measured alone, and only while one looks: it is a
 *  provider because those begin before the app does. */
class Traced : ContentProvider() {
    @OptIn(InternalComposeTracingApi::class)
    override fun onCreate(): Boolean {
        Composer.setTracer(object : CompositionTracer {
            override fun isTraceInProgress() = Trace.isEnabled()
            // `me.leoank.saarthi.SessionRow (Home.kt:281)`
            override fun traceEventStart(key: Int, dirty1: Int, dirty2: Int, info: String) = Trace.beginSection(info.removePrefix("me.leoank.saarthi.").take(120))
            override fun traceEventEnd() = Trace.endSection()
        })
        return true
    }

    override fun query(uri: Uri, columns: Array<String>?, where: String?, with: Array<String>?, order: String?) = null
    override fun getType(uri: Uri) = null
    override fun insert(uri: Uri, values: ContentValues?) = null
    override fun delete(uri: Uri, where: String?, with: Array<String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, where: String?, with: Array<String>?) = 0
}
