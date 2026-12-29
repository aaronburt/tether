package dev.tether.app

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import uniffi.tether_core.Notification as Forwarded
import uniffi.tether_core.NotificationRef

class NotificationForwarder : NotificationListenerService() {
    private val app get() = application as TetherApp
    private val shown = mutableMapOf<String, Forwarded>()
    private val icons = mutableMapOf<String, ByteArray?>()

    override fun onListenerConnected() {
        app.links.forwarder = this
        if (app.links.store.load().isNotEmpty()) LinkService.refresh(this)
    }

    override fun onListenerDisconnected() {
        if (app.links.forwarder === this) app.links.forwarder = null
        shown.clear()
    }

    fun dismiss(items: List<NotificationRef>) {
        val requested = items.associate { it.key to it.time }
        try {
            val keys = getActiveNotifications(requested.keys.toTypedArray()).orEmpty()
                .filter { posted ->
                    shown[posted.key]?.time == posted.postTime && requested[posted.key] == posted.postTime &&
                        posted.isClearable && eligible(posted)
                }
                .map { it.key }
            if (keys.isNotEmpty()) cancelNotifications(keys.toTypedArray())
        } catch (_: SecurityException) {
            onListenerDisconnected()
        }
    }

    private fun eligible(posted: StatusBarNotification): Boolean {
        val skipped = Notification.FLAG_ONGOING_EVENT or
            Notification.FLAG_FOREGROUND_SERVICE or
            Notification.FLAG_GROUP_SUMMARY
        return posted.notification.flags and skipped == 0 && app.choices.forwards(posted.packageName)
    }

    override fun onNotificationPosted(posted: StatusBarNotification) {
        val notification = posted.notification
        if (!eligible(posted)) return

        val extras = notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = (
            extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
                ?: extras.getCharSequence(Notification.EXTRA_TEXT)
            )?.toString().orEmpty()
        if (title.isEmpty() && text.isEmpty()) return
        val previous = shown[posted.key]
        if (previous?.title == title && previous.text == text) return

        val name = label(posted.packageName)
        icons.getOrPut(posted.packageName) { appIcon(this, posted.packageName) }
            ?.let { app.links.icon(name, it) }
        val forwarded = Forwarded(posted.key, name, title, text, posted.postTime)
        shown[posted.key] = forwarded
        app.links.notify(forwarded)
    }

    override fun onNotificationRemoved(removed: StatusBarNotification) {
        if (shown.remove(removed.key) != null) app.links.remove(removed.key)
    }

    private fun label(name: String) = runCatching {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(name, 0)).toString()
    }.getOrDefault(name)
}
