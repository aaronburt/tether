package dev.tether.app

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import uniffi.tether_core.Notification as Forwarded

class NotificationForwarder : NotificationListenerService() {
    private val app get() = application as TetherApp
    private val shown = mutableMapOf<String, Pair<String, String>>()
    private val icons = mutableMapOf<String, ByteArray?>()

    override fun onListenerConnected() {
        if (app.links.store.load().isNotEmpty()) LinkService.refresh(this)
    }

    override fun onNotificationPosted(posted: StatusBarNotification) {
        val notification = posted.notification
        val skipped = Notification.FLAG_ONGOING_EVENT or
            Notification.FLAG_FOREGROUND_SERVICE or
            Notification.FLAG_GROUP_SUMMARY
        if (notification.flags and skipped != 0) return
        if (!app.choices.forwards(posted.packageName)) return

        val extras = notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = (
            extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
                ?: extras.getCharSequence(Notification.EXTRA_TEXT)
            )?.toString().orEmpty()
        if (title.isEmpty() && text.isEmpty()) return
        if (shown.put(posted.key, title to text) == title to text) return

        val name = label(posted.packageName)
        icons.getOrPut(posted.packageName) { appIcon(this, posted.packageName) }
            ?.let { app.links.icon(name, it) }
        app.links.notify(Forwarded(posted.key, name, title, text, posted.postTime))
    }

    override fun onNotificationRemoved(removed: StatusBarNotification) {
        if (shown.remove(removed.key) != null) app.links.remove(removed.key)
    }

    private fun label(name: String) = runCatching {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(name, 0)).toString()
    }.getOrDefault(name)
}
