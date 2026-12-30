package dev.tether.app

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import uniffi.tether_core.Notification as Forwarded
import uniffi.tether_core.NotificationRef
import uniffi.tether_core.notificationSnapshotLimit

fun isMediaPlayer(notification: Notification) =
    notification.extras.containsKey(Notification.EXTRA_MEDIA_SESSION)

class NotificationForwarder : NotificationListenerService() {
    private val app get() = application as TetherApp
    private val shown = mutableMapOf<String, Forwarded>()
    private val pulled = mutableMapOf<String, Long>()
    private val icons = mutableMapOf<String, ByteArray?>()

    override fun onListenerConnected() {
        app.links.notificationForwarder = this
        app.links.refreshMedia()
        if (app.links.store.load().getOrNull()?.isNotEmpty() == true) LinkService.refresh(this)
    }

    override fun onListenerDisconnected() {
        if (app.links.notificationForwarder === this) {
            app.links.notificationForwarder = null
            app.links.refreshMedia()
        }
        shown.clear()
        pulled.clear()
    }

    fun dismiss(items: List<NotificationRef>) {
        val requested = items.associate { it.key to it.time }
        try {
            val keys = getActiveNotifications(requested.keys.toTypedArray()).orEmpty()
                .filter { posted ->
                    val wasMirrored = shown[posted.key]?.time == posted.postTime ||
                        pulled[posted.key] == posted.postTime
                    wasMirrored && requested[posted.key] == posted.postTime &&
                        posted.isClearable && eligible(posted)
                }
                .map { it.key }
            if (keys.isNotEmpty()) cancelNotifications(keys.toTypedArray())
        } catch (_: SecurityException) {
            onListenerDisconnected()
        }
    }

    fun silenceCalls(on: Boolean): Boolean = runCatching {
        requestListenerHints(if (on) HINT_HOST_DISABLE_CALL_EFFECTS else 0)
    }.isSuccess

    private fun eligible(posted: StatusBarNotification): Boolean {
        val skipped = Notification.FLAG_ONGOING_EVENT or
            Notification.FLAG_FOREGROUND_SERVICE or
            Notification.FLAG_GROUP_SUMMARY
        return posted.notification.flags and skipped == 0 &&
            !isMediaPlayer(posted.notification) &&
            app.choices.forwards(posted.packageName)
    }

    fun activeForMirroring(): List<Forwarded>? {
        val active = try {
            activeNotifications ?: return null
        } catch (_: SecurityException) {
            return null
        }
        return active.sortedByDescending { it.postTime }.asSequence()
            .mapNotNull { posted -> forwarded(posted)?.let { posted.packageName to it } }
            .take(notificationSnapshotLimit().toInt())
            .map { (packageName, notification) ->
                pulled[notification.key] = notification.time
                sendIcon(packageName, notification.app)
                notification
            }
            .toList()
    }

    override fun onNotificationPosted(posted: StatusBarNotification) {
        val notification = forwarded(posted) ?: return
        val previous = shown[notification.key]
        if (previous?.title == notification.title && previous.text == notification.text) return
        shown[notification.key] = notification
        sendIcon(posted.packageName, notification.app)
        app.links.notify(notification)
    }

    override fun onNotificationRemoved(removed: StatusBarNotification) {
        val wasPulled = pulled.remove(removed.key) != null
        if (shown.remove(removed.key) != null || wasPulled) app.links.remove(removed.key)
    }

    private fun forwarded(posted: StatusBarNotification): Forwarded? {
        val notification = posted.notification
        if (!eligible(posted)) return null

        val extras = notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = (
            extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
                ?: extras.getCharSequence(Notification.EXTRA_TEXT)
            )?.toString().orEmpty()
        if (title.isEmpty() && text.isEmpty()) return null

        return Forwarded(posted.key, label(posted.packageName), title, text, posted.postTime)
    }

    private fun sendIcon(packageName: String, label: String) {
        icons.getOrPut(packageName) { appIcon(this, packageName) }
            ?.let { app.links.icon(label, it) }
    }

    private fun label(name: String) = runCatching {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(name, 0)).toString()
    }.getOrDefault(name)
}
