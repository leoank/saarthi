package me.leoank.saarthi

import android.Manifest
import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.UnifiedPush
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import uniffi.saarthi_core.Hub
import uniffi.saarthi_core.shownName
import uniffi.saarthi_core.shownText

/** Notifications through UnifiedPush (ADR-0026): the ntfy app on the phone is the
 *  distributor; saarthi registers with it, gives the endpoint to the hub, and shows each
 *  message as its own notification, with Deny on a permission request, and Allow where all of the call can be seen there and the phone is unlocked for it. */
object Push {
    private const val TAG = "saarthi.push"
    private const val CHANNEL = "waiting"

    /** Whether the app is in front: then it shows what a push would say, and stays quiet. */
    @Volatile
    var inFront = false

    /** A push's channel, by its kind: something that needs the owner rises, something that
     *  finished falls (android/sound/chimes.py); anything else keeps the default sound.
     *  A channel's sound is fixed once it exists, so a new sound needs a new channel id. */
    private fun channel(context: Context, kind: String): String {
        val (id, name, sound) = when (kind) {
            "permission", "question" -> Triple("needs_you", "Needs you", R.raw.chime_needs_you)
            "turn", "ended" -> Triple("finished", "Finished", R.raw.chime_finished)
            else -> Triple(CHANNEL, "Waiting for you", null)
        }
        val ch = NotificationChannel(id, name, NotificationManager.IMPORTANCE_HIGH)
        if (sound != null) {
            val attrs = android.media.AudioAttributes.Builder()
                .setUsage(android.media.AudioAttributes.USAGE_NOTIFICATION)
                .setContentType(android.media.AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build()
            ch.setSound(android.net.Uri.parse("android.resource://${context.packageName}/$sound"), attrs)
        }
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(ch)
        return id
    }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /** After connecting: ask for the notification permission and register with the
     *  phone's distributor; the endpoint arrives in [Receiver.onNewEndpoint]. */
    fun start(activity: Activity) {
        if (Build.VERSION.SDK_INT >= 33 &&
            activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
        }
        UnifiedPush.tryUseCurrentOrDefaultDistributor(activity) { found ->
            if (found) UnifiedPush.register(activity) else Log.w(TAG, "no UnifiedPush distributor on this phone")
        }
    }

    /** Opens a connection to the active hub, for work outside the UI. */
    suspend fun hub(context: Context): Hub {
        val hub = HubStore(context.getSharedPreferences("saarthi", 0)).current() ?: error("no hub is set up")
        return hub.connect(context)
    }

    fun launch(block: suspend () -> Unit) = scope.launch {
        try {
            block()
        } catch (e: Exception) {
            Log.w(TAG, "push work failed", e)
        }
    }

    fun show(context: Context, json: String) {
        val m = JSONObject(json)
        val manager = context.getSystemService(NotificationManager::class.java)
        val channel = channel(context, m.optString("kind"))
        // A usage alert has no session; its key tells it apart.
        val id = (m.optString("pending_id").ifEmpty { m.optString("session_id") }.ifEmpty { m.optString("key") }).hashCode()
        val open = PendingIntent.getActivity(
            context, id,
            Intent(context, MainActivity::class.java)
                .putExtra("node_id", m.optString("node_id"))
                .putExtra("session_id", m.optString("session_id"))
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val builder = android.app.Notification.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(shownName(m.optString("title")))
            .setContentText(shownText(m.optString("body")))
            .setStyle(android.app.Notification.BigTextStyle().bigText(shownText(m.optString("body"))))
            .setContentIntent(open)
            .setAutoCancel(true)
        if (m.optString("kind") == "permission") {
            val said = { name: String -> if (m.has(name)) m.optBoolean(name) else null }
            // Whoever holds the phone locked may deny and not allow. Before Android 12 a button cannot ask for that.
            val here = Build.VERSION.SDK_INT >= 31 && allowedFromNotification(m.optString("title"), m.optString("body"), said("whole"), said("sandbox_off"), context.resources.configuration.fontScale)
            if (!here) builder.addAction(android.app.Notification.Action.Builder(null, "See all", open).build())
            for (decision in if (here) listOf("allow", "deny") else listOf("deny")) {
                val intent = Intent(context, ActionReceiver::class.java)
                    .setAction("me.leoank.saarthi.$decision")
                    .putExtra("pending_id", m.getString("pending_id"))
                    .putExtra("notification", id)
                val action = PendingIntent.getBroadcast(
                    context, id * 2 + decision.length, intent,
                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                )
                val label = decision.replaceFirstChar { it.uppercase() }
                val button = android.app.Notification.Action.Builder(null, label, action)
                if (Build.VERSION.SDK_INT >= 31 && decision == "allow") button.setAuthenticationRequired(true)
                builder.addAction(button.build())
            }
        }
        manager.notify(id, builder.build())
    }

    class Receiver : PushService() {
        override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
            val prefs = getSharedPreferences("saarthi", 0)
            prefs.edit().putString("push_endpoint", endpoint.url).apply()
            launch { hub(this).registerPush(endpoint.url) }
        }

        override fun onMessage(message: PushMessage, instance: String) {
            if (inFront) return
            show(this, String(message.content))
        }

        override fun onRegistrationFailed(reason: FailedReason, instance: String) {
            Log.w(TAG, "UnifiedPush registration failed: $reason")
        }

        override fun onUnregistered(instance: String) {
            val prefs = getSharedPreferences("saarthi", 0)
            val endpoint = prefs.getString("push_endpoint", null) ?: return
            prefs.edit().remove("push_endpoint").apply()
            launch { hub(this).unregisterPush(endpoint) }
        }
    }

    /** Allow or Deny tapped on a notification. */
    class ActionReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val pendingId = intent.getStringExtra("pending_id") ?: return
            val done = goAsync()
            val app = context.applicationContext
            launch {
                try {
                    val h = hub(app)
                    if (intent.action?.endsWith("allow") == true) h.allow(pendingId)
                    else h.deny(pendingId, "Denied from the saarthi notification")
                    app.getSystemService(NotificationManager::class.java)
                        .cancel(intent.getIntExtra("notification", 0))
                } finally {
                    done.finish()
                }
            }
        }
    }
}
