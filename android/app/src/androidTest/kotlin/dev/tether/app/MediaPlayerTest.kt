package dev.tether.app

import android.app.Notification
import android.media.session.MediaSession
import android.media.session.PlaybackState
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.MediaAction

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
    fun playerActionsFollowTheSessionAndVolumeCapabilities() {
        val flags = PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT
        assertEquals(listOf(MediaAction.PAUSE, MediaAction.NEXT), mediaActions(true, flags, false))
        assertEquals(
            listOf(MediaAction.PLAY, MediaAction.NEXT, MediaAction.VOLUME_DOWN, MediaAction.VOLUME_UP),
            mediaActions(false, flags, true),
        )
        assertTrue(mediaActions(true, PlaybackState.ACTION_PLAY, false).isEmpty())
        assertTrue(mediaActions(false, PlaybackState.ACTION_PAUSE, false).isEmpty())
        assertEquals(
            listOf(MediaAction.PREVIOUS),
            mediaActions(false, PlaybackState.ACTION_SKIP_TO_PREVIOUS, false),
        )
    }

    @Test
    fun otherNotificationsAreNotPlayers() {
        assertFalse(isMediaPlayer(builder().build()))
        assertFalse(isMediaPlayer(builder().setStyle(Notification.MediaStyle()).build()))
    }
}
