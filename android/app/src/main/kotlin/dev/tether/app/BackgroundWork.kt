package dev.tether.app

import android.app.Notification

private const val JOURNEY_STYLE = "android.app.Notification\$ProgressStyle"

fun isBackgroundWork(notification: Notification, silent: Boolean): Boolean {
    val running = Notification.FLAG_ONGOING_EVENT or Notification.FLAG_FOREGROUND_SERVICE
    if (notification.flags and running != 0) return true
    if (notification.extras.getString(Notification.EXTRA_TEMPLATE) == JOURNEY_STYLE) return false
    return hasUnfinishedProgress(notification) || silent && notification.category in
        setOf(Notification.CATEGORY_PROGRESS, Notification.CATEGORY_SERVICE)
}

private fun hasUnfinishedProgress(notification: Notification): Boolean {
    val extras = notification.extras
    val most = extras.getInt(Notification.EXTRA_PROGRESS_MAX)
    return extras.getBoolean(Notification.EXTRA_PROGRESS_INDETERMINATE) ||
        most > 0 && extras.getInt(Notification.EXTRA_PROGRESS) < most
}
