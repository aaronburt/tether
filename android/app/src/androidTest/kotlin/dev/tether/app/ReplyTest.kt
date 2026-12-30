package dev.tether.app

import android.app.Notification
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import androidx.core.content.ContextCompat
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
class ReplyTest {
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val received = LinkedBlockingQueue<String>()

    private fun intent(): PendingIntent {
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        return PendingIntent.getBroadcast(app, 0, Intent(ANSWER).setPackage(app.packageName), flags)
    }

    private fun action(input: RemoteInput?, intent: PendingIntent = intent()): Notification.Action {
        val builder = Notification.Action.Builder(null, "Reply", intent)
        input?.let(builder::addRemoteInput)
        return builder.build()
    }

    private fun notification(vararg actions: Notification.Action): Notification {
        val builder = Notification.Builder(app, "reply-test")
            .setSmallIcon(R.drawable.status)
            .setContentTitle("Alex")
        actions.forEach { builder.addAction(it) }
        return builder.build()
    }

    @Test
    fun onlyATypedReplyActionIsOffered() {
        assertNull(replyAction(notification()))
        assertNull(replyAction(notification(action(null))))
        val choicesOnly = RemoteInput.Builder("choice").setAllowFreeFormInput(false).build()
        assertNull(replyAction(notification(action(choicesOnly))))
        val typed = RemoteInput.Builder("answer").build()
        assertNotNull(replyAction(notification(action(null), action(typed))))
    }

    @Test
    fun theTypedTextReachesTheAppAndACancelledActionFails() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence("answer")
                received.add(text.toString())
            }
        }
        ContextCompat.registerReceiver(
            app,
            receiver,
            IntentFilter(ANSWER),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        try {
            val target = intent()
            val reply = action(RemoteInput.Builder("answer").build(), target)
            assertTrue(sendReply(app, reply, "on my way 🙂"))
            assertEquals("on my way 🙂", received.poll(10, TimeUnit.SECONDS))
            target.cancel()
            assertFalse(sendReply(app, reply, "too late"))
        } finally {
            app.unregisterReceiver(receiver)
        }
    }

    private companion object {
        const val ANSWER = "dev.tether.app.test.ANSWER"
    }
}
