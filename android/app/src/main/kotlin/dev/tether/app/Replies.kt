package dev.tether.app

import android.app.Notification
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle

fun replyAction(notification: Notification): Notification.Action? {
    val usable = notification.actions.orEmpty().filter { action ->
        val intent = action.actionIntent
        intent != null &&
            (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || !intent.isActivity) &&
            action.remoteInputs.orEmpty().any { it.allowFreeFormInput }
    }
    return usable.firstOrNull {
        it.semanticAction == Notification.Action.SEMANTIC_ACTION_REPLY
    } ?: usable.firstOrNull()
}

fun sendReply(context: Context, action: Notification.Action, text: String): Boolean {
    val inputs = action.remoteInputs.orEmpty()
    val target = inputs.firstOrNull { it.allowFreeFormInput } ?: return false
    val filled = Intent()
    RemoteInput.addResultsToIntent(
        inputs,
        filled,
        Bundle().apply { putCharSequence(target.resultKey, text) },
    )
    RemoteInput.setResultsSource(filled, RemoteInput.SOURCE_FREE_FORM_INPUT)
    return try {
        action.actionIntent.send(context, 0, filled)
        true
    } catch (_: PendingIntent.CanceledException) {
        false
    }
}
