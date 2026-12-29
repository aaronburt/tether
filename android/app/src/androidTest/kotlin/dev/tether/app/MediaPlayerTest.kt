package dev.tether.app

import android.app.Notification
import android.media.session.MediaSession
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class MediaPlayerTest {
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()

    private fun builder() = Notification.Builder(app, "media-test")
        .setSmallIcon(R.drawable.status)
        .setContentTitle("clip.mp4")

    @Test
    fun aNotificationWithAMediaSessionIsAPlayer() {
        val session = MediaSession(app, "media-test")
        try {
            val style = Notification.MediaStyle().setMediaSession(session.sessionToken)
            assertTrue(isMediaPlayer(builder().setStyle(style).build()))
        } finally {
            session.release()
        }
    }

    @Test
    fun otherNotificationsAreNotPlayers() {
        assertFalse(isMediaPlayer(builder().build()))
        assertFalse(isMediaPlayer(builder().setStyle(Notification.MediaStyle()).build()))
    }
}
