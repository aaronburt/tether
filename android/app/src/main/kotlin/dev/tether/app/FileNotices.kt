package dev.tether.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.text.format.Formatter
import uniffi.tether_core.FileResult

private const val PROGRESS = "file_progress"
private const val RESULTS = "files"
private const val NOTICE = 2
private const val SHOW_EVERY = 1_000L
private const val STEPS = 1000
private const val EXTRA_PC = "dev.tether.app.PC"
private const val EXTRA_TRANSFER = "dev.tether.app.TRANSFER"

class Transfer(val key: String, val name: String, val size: Long, val sending: Boolean) {
    var done = 0L
    var shownAt: Long? = null
}

class FileNotices(
    private val context: Context,
    private val pcId: String,
    private val pcName: () -> String,
) {
    private val manager = context.getSystemService(NotificationManager::class.java)

    init {
        manager.createNotificationChannel(
            NotificationChannel(PROGRESS, "File progress", NotificationManager.IMPORTANCE_LOW),
        )
        manager.createNotificationChannel(
            NotificationChannel(RESULTS, "Files from your PCs", NotificationManager.IMPORTANCE_DEFAULT),
        )
    }

    fun progress(transfer: Transfer) {
        val now = SystemClock.elapsedRealtime()
        if (transfer.shownAt?.let { now - it < SHOW_EVERY } == true) return
        transfer.shownAt = now
        val amount = "${readable(transfer.done)} of ${readable(transfer.size)}"
        moving(transfer, if (transfer.sending) "To ${pcName()}, $amount" else "From ${pcName()}, $amount")
    }

    fun paused(transfer: Transfer) {
        transfer.shownAt = null
        moving(transfer, "Waiting for ${pcName()}")
    }

    private fun readable(bytes: Long) = Formatter.formatShortFileSize(context, bytes)

    private fun moving(transfer: Transfer, text: String) {
        val cancel = PendingIntent.getBroadcast(
            context,
            0,
            Intent(context, CancelFileReceiver::class.java)
                .setData(Uri.fromParts("transfer", pcId, transfer.key))
                .putExtra(EXTRA_PC, pcId)
                .putExtra(EXTRA_TRANSFER, transfer.key),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val portion = if (transfer.size > 0) transfer.done * STEPS / transfer.size else 0
        show(
            transfer,
            Notification.Builder(context, PROGRESS)
                .setContentTitle(transfer.name)
                .setContentText(text)
                .setProgress(STEPS, portion.toInt(), false)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .addAction(Notification.Action.Builder(null, "Cancel", cancel).build()),
        )
    }

    fun sent(transfer: Transfer, result: FileResult) = when (result) {
        FileResult.SAVED -> ended(transfer, PROGRESS, "Sent to ${pcName()}")
        FileResult.CANCELLED -> clear(transfer)
        FileResult.NO_SPACE -> ended(transfer, RESULTS, "${pcName()} is out of space")
        else -> ended(transfer, RESULTS, "Could not be sent to ${pcName()}")
    }

    fun received(transfer: Transfer, savedAs: String, uri: Uri) {
        val open = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, fileType(savedAs))
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        val tapped = PendingIntent.getActivity(
            context,
            0,
            Intent.createChooser(open, null).setIdentifier(uri.toString()),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        show(
            transfer,
            Notification.Builder(context, RESULTS)
                .setContentTitle(savedAs)
                .setContentText("From ${pcName()}, saved in Downloads")
                .setContentIntent(tapped)
                .setAutoCancel(true),
        )
    }

    fun dropped(transfer: Transfer, result: FileResult) = when (result) {
        FileResult.NO_SPACE -> ended(transfer, RESULTS, "This phone is out of space")
        FileResult.FAILED -> ended(transfer, RESULTS, "Could not be received from ${pcName()}")
        else -> clear(transfer)
    }

    private fun ended(transfer: Transfer, channel: String, text: String) = show(
        transfer,
        Notification.Builder(context, channel)
            .setContentTitle(transfer.name)
            .setContentText(text)
            .setAutoCancel(true),
    )

    private fun clear(transfer: Transfer) = manager.cancel(tag(transfer), NOTICE)

    private fun tag(transfer: Transfer) = "$pcId/${transfer.key}"

    private fun show(transfer: Transfer, notice: Notification.Builder) = manager.notify(
        tag(transfer),
        NOTICE,
        notice.setSmallIcon(R.drawable.status)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .build(),
    )
}

class CancelFileReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pc = intent.getStringExtra(EXTRA_PC) ?: return
        val transfer = intent.getStringExtra(EXTRA_TRANSFER) ?: return
        (context.applicationContext as TetherApp).links.cancelFile(pc, transfer)
    }
}
