package dev.tether.app

import android.app.Notification
import android.graphics.Bitmap
import android.graphics.Color
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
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

    private fun length(millis: Long?) = trackLength(
        MediaMetadata.Builder().apply {
            millis?.let { putLong(MediaMetadata.METADATA_KEY_DURATION, it) }
        }.build(),
    )

    private fun playback(state: Int, position: Long, speed: Float, actions: Long = PlaybackState.ACTION_SEEK_TO) =
        PlaybackState.Builder().setActions(actions).setState(state, position, speed, 1_000L).build()

    @Test
    fun thePositionMovesOnlyWhilePlayingAndStopsAtTheEnd() {
        val song = length(238_000L)
        val playing = playback(PlaybackState.STATE_PLAYING, 84_000L, 1.5f)
        val now = checkNotNull(mediaProgress(4u, playing, song, now = 3_000L))
        assertEquals(87_000uL, now.position)
        assertEquals(238_000uL, now.duration)
        assertEquals(150u, now.rate)
        assertTrue(now.canSeek && !now.live)
        assertEquals(238_000uL, mediaProgress(4u, playing, song, now = 900_000L)?.position)

        for (state in listOf(PlaybackState.STATE_PAUSED, PlaybackState.STATE_BUFFERING)) {
            val still = checkNotNull(mediaProgress(4u, playback(state, 84_000L, 1f), song, now = 3_000L))
            assertEquals(84_000uL, still.position)
            assertEquals(0u, still.rate)
        }
    }

    @Test
    fun aPlayerThatSharesLessCannotJump() {
        val playing = playback(PlaybackState.STATE_PLAYING, 84_000L, 1f)
        val fixed = playback(PlaybackState.STATE_PLAYING, 84_000L, 1f, PlaybackState.ACTION_PAUSE)
        assertFalse(checkNotNull(mediaProgress(4u, fixed, length(238_000L))).canSeek)

        val live = checkNotNull(mediaProgress(4u, playing, length(-1L)))
        assertTrue(live.live && !live.canSeek)
        assertNull(live.duration)

        val unstated = checkNotNull(mediaProgress(4u, playing, length(null)))
        assertFalse(unstated.live || unstated.canSeek)
        assertNull(mediaProgress(4u, playback(PlaybackState.STATE_PLAYING, -1L, 1f), length(238_000L)))
    }

    @Test
    fun aBusyCoverStillFitsInOneMessage() {
        val side = 1_000
        val noise = IntArray(side * side) { (it * 2_654_435_761L).toInt() or Color.BLACK }
        val busy = Bitmap.createBitmap(noise, side, side, Bitmap.Config.ARGB_8888)
        val cover = checkNotNull(coverJpeg(busy))
        assertTrue("${cover.size}", cover.size <= 45 * 1024)
        assertNotNull(mediaCover(MediaMetadata.Builder().putBitmap(MediaMetadata.METADATA_KEY_ART, busy).build()))
        assertNull(mediaCover(MediaMetadata.Builder().build()))
    }

    @Test
    fun otherNotificationsAreNotPlayers() {
        assertFalse(isMediaPlayer(builder().build()))
        assertFalse(isMediaPlayer(builder().setStyle(Notification.MediaStyle()).build()))
    }
}
