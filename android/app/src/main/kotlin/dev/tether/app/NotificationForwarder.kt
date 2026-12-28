package dev.tether.app

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import uniffi.tether_core.Notification as Forwarded

class NotificationForwarder : NotificationListenerService() {
    private val app get() = application as TetherApp
    private val shown = mutableMapOf<String, Pair<String, String>>()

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

        app.links.notify(
            Forwarded(posted.key, label(posted.packageName), title, text, posted.postTime),
        )
    }

    override fun onNotificationRemoved(removed: StatusBarNotification) {
        if (shown.remove(removed.key) != null) app.links.remove(removed.key)
    }

    private fun label(name: String) = runCatching {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(name, 0)).toString()
    }.getOrDefault(name)
}
