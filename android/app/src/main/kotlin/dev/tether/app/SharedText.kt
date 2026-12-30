package dev.tether.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import java.util.concurrent.atomic.AtomicInteger

private const val CHANNEL = "shared_text"
private const val EXTRA_SHARED = "dev.tether.app.SHARED"
private const val MAX_SHARED_BYTES = 8192
private val nextNotice = AtomicInteger((System.currentTimeMillis() % 1_000_000).toInt() + 1000)

fun canShare(text: String) =
    text.isNotBlank() && text.toByteArray().size <= MAX_SHARED_BYTES

fun webLink(text: String): Uri? {
    val trimmed = text.trim()
    if (trimmed.any { it.isWhitespace() || it.isISOControl() }) return null
    val link = Uri.parse(trimmed).normalizeScheme()
    val web = link.scheme == "https" || link.scheme == "http"
    return link.takeIf { web && !it.host.isNullOrEmpty() }
}

fun showSharedText(context: Context, from: String, text: String): Boolean {
    val manager = context.getSystemService(NotificationManager::class.java)
    manager.createNotificationChannel(
        NotificationChannel(CHANNEL, "Links and text from your PCs", NotificationManager.IMPORTANCE_HIGH),
    )
    val blocked = !manager.areNotificationsEnabled() ||
        manager.getNotificationChannel(CHANNEL)?.importance == NotificationManager.IMPORTANCE_NONE
    if (blocked) return false
    val id = nextNotice.incrementAndGet()
    val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    val copy = PendingIntent.getBroadcast(
        context,
        id,
        Intent(context, CopyReceiver::class.java).putExtra(EXTRA_SHARED, text),
        flags,
    )
    val open = webLink(text)?.let {
        PendingIntent.getActivity(context, id, Intent(Intent.ACTION_VIEW, it), flags)
    }
    val notice = Notification.Builder(context, CHANNEL)
        .setSmallIcon(R.drawable.status)
        .setContentTitle("From $from")
        .setContentText(text)
        .setStyle(Notification.BigTextStyle().bigText(text))
        .setVisibility(Notification.VISIBILITY_PRIVATE)
        .setContentIntent(open ?: copy)
        .setAutoCancel(true)
    if (open != null) notice.addAction(Notification.Action.Builder(null, "Open", open).build())
    notice.addAction(Notification.Action.Builder(null, "Copy", copy).build())
    manager.notify(id, notice.build())
    return true
}

class CopyReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val text = intent.getStringExtra(EXTRA_SHARED) ?: return
        context.getSystemService(ClipboardManager::class.java)
            .setPrimaryClip(ClipData.newPlainText("Tether", text))
    }
}
