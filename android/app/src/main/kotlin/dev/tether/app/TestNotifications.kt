package dev.tether.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.service.notification.StatusBarNotification
import java.util.concurrent.atomic.AtomicInteger
import kotlin.random.Random

private const val ALERTING = "debug_alerting"
private const val SILENT = "debug_silent"
private const val TAG = "debug"
private const val EXTRA_ID = "dev.tether.app.TEST_ID"
private const val ANSWER = "answer"
private const val BURST = 10
private const val BRIEF_MS = 2_000L
private const val CHANGE_MS = 3_000L
private const val REMOVE_MS = 5_000L
private val nextId = AtomicInteger((System.currentTimeMillis() % 1_000_000).toInt())
private val later = Handler(Looper.getMainLooper())

enum class TestNotification(val title: String, val summary: String) {
    Message("Message", "Answer it from the PC. Needs Allow replies from PCs"),
    SignInCode("Sign-in code", "A new code each time. Android 15 and later may hide it"),
    LongText("Long text", "Three paragraphs"),
    NoTitle("No title", "Only text, as some apps send"),
    OtherScripts("Emoji and other scripts", "Georgian, Chinese and Arabic"),
    Burst("Ten at once", "All ten should reach the PC"),
    Changing("Changing text", "The text changes after 3 seconds, here and on the PC"),
    TakenBack("Taken back", "Disappears here and on the PC after 5 seconds"),
    Silent("Silent", "No sound. Reaches the PC after 5 seconds"),
    Brief("Silent and brief", "Gone after 2 seconds, so it should not reach the PC"),
    Download("Download", "Should reach the PC only when it finishes, after 3 seconds"),
}

fun isTestNotification(context: Context, posted: StatusBarNotification) =
    posted.packageName == context.packageName &&
        posted.notification.channelId in setOf(ALERTING, SILENT)

fun canPost(manager: NotificationManager, channel: String) =
    manager.areNotificationsEnabled() &&
        manager.getNotificationChannel(channel)?.importance != NotificationManager.IMPORTANCE_NONE

fun sendTestNotification(context: Context, kind: TestNotification): Boolean {
    val app = context.applicationContext
    val manager = app.getSystemService(NotificationManager::class.java)
    manager.createNotificationChannels(
        listOf(
            NotificationChannel(
                ALERTING,
                "Test notifications",
                NotificationManager.IMPORTANCE_DEFAULT,
            ),
            NotificationChannel(
                SILENT,
                "Silent test notifications",
                NotificationManager.IMPORTANCE_LOW,
            ),
        ),
    )
    val silent = kind == TestNotification.Silent || kind == TestNotification.Brief
    val channel = if (silent) SILENT else ALERTING
    if (!canPost(manager, channel)) return false

    val id = nextId.incrementAndGet()
    fun post(title: String?, text: String, id: Int) =
        manager.notify(TAG, id, content(app, channel, title, text).build())

    when (kind) {
        TestNotification.Message -> manager.notify(TAG, id, message(app, id, "Are you free later?"))
        TestNotification.SignInCode ->
            post("Example Bank", "Your verification code is ${Random.nextInt(100_000, 1_000_000)}", id)
        TestNotification.LongText -> post("Long text", LONG_TEXT, id)
        TestNotification.NoTitle -> post(null, "This notification has no title", id)
        TestNotification.OtherScripts ->
            post("Emoji 🙂👩‍👩‍👧", "ქართული 中文 العربية 🇬🇪 👍🏽", id)
        TestNotification.Burst -> repeat(BURST) {
            post("Ten at once", "Number ${it + 1} of $BURST", nextId.incrementAndGet())
        }
        TestNotification.Changing -> {
            post("Changing text", "Before the change", id)
            later.postDelayed({ post("Changing text", "After the change", id) }, CHANGE_MS)
        }
        TestNotification.TakenBack -> {
            post("Taken back", "Disappears after 5 seconds", id)
            later.postDelayed({ manager.cancel(TAG, id) }, REMOVE_MS)
        }
        TestNotification.Silent -> post("Silent", "This one made no sound", id)
        TestNotification.Brief -> {
            post("Silent and brief", "This should stay on the phone", id)
            later.postDelayed({ manager.cancel(TAG, id) }, BRIEF_MS)
        }
        TestNotification.Download -> {
            val unfinished = content(app, channel, "Downloading", "This should stay on the phone")
                .setProgress(100, 40, false)
            manager.notify(TAG, id, unfinished.build())
            later.postDelayed({ post("Download finished", "holiday.zip", id) }, CHANGE_MS)
        }
    }
    return true
}

fun clearTestNotifications(context: Context) {
    val manager = context.getSystemService(NotificationManager::class.java)
    later.removeCallbacksAndMessages(null)
    manager.activeNotifications
        .filter { isTestNotification(context, it) && it.tag == TAG }
        .forEach { manager.cancel(it.tag, it.id) }
}

private fun content(context: Context, channel: String, title: String?, text: String) =
    Notification.Builder(context, channel)
        .setSmallIcon(R.drawable.status)
        .setContentTitle(title)
        .setContentText(text)
        .setStyle(Notification.BigTextStyle().bigText(text))

private fun message(context: Context, id: Int, text: String): Notification {
    val flags = PendingIntent.FLAG_UPDATE_CURRENT or
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
    val answered = PendingIntent.getBroadcast(
        context,
        id,
        Intent(context, TestReplyReceiver::class.java).putExtra(EXTRA_ID, id),
        flags,
    )
    val reply = Notification.Action.Builder(null, "Reply", answered)
        .addRemoteInput(RemoteInput.Builder(ANSWER).setLabel("Reply").build())
        .setSemanticAction(Notification.Action.SEMANTIC_ACTION_REPLY)
        .build()
    return content(context, ALERTING, "Alex", text)
        .setCategory(Notification.CATEGORY_MESSAGE)
        .setOnlyAlertOnce(true)
        .addAction(reply)
        .build()
}

class TestReplyReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val answer = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(ANSWER) ?: return
        val id = intent.getIntExtra(EXTRA_ID, 0)
        context.getSystemService(NotificationManager::class.java)
            .notify(TAG, id, message(context, id, "You replied: $answer"))
    }
}

private val LONG_TEXT = listOf(
    "This is the first paragraph of a long notification. It has more text than fits on one " +
        "line, so the PC has to wrap it or cut it.",
    "The second paragraph follows an empty line. Both should still be separate on the PC.",
    "The third paragraph is the last one, and it ends with the word done.",
).joinToString("\n\n")
