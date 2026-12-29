package dev.tether.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.RingtoneManager
import android.os.Handler
import android.os.Looper

class Ringer(private val context: Context, private val changed: () -> Unit) {
    private val handler = Handler(Looper.getMainLooper())
    private val audio = context.getSystemService(AudioManager::class.java)
    private val notifications = context.getSystemService(NotificationManager::class.java)
    private val timeout = Runnable { stop() }
    private var player: MediaPlayer? = null
    private var previousVolume = 0

    @Volatile
    var ringing = false
        private set

    fun start() {
        if (ringing) {
            handler.removeCallbacks(timeout)
            handler.postDelayed(timeout, LONGEST_RING)
            return
        }
        previousVolume = audio.getStreamVolume(AudioManager.STREAM_ALARM)
        setVolume(audio.getStreamMaxVolume(AudioManager.STREAM_ALARM))
        player = play()
        if (player == null) {
            setVolume(previousVolume)
            return
        }
        ringing = true
        notifications.createNotificationChannel(
            NotificationChannel(CHANNEL, "Ring this phone", NotificationManager.IMPORTANCE_HIGH)
                .apply { setSound(null, null) },
        )
        notifications.notify(ID, notice())
        handler.postDelayed(timeout, LONGEST_RING)
        changed()
    }

    fun stop() {
        if (!ringing) return
        handler.removeCallbacks(timeout)
        player?.release()
        player = null
        setVolume(previousVolume)
        notifications.cancel(ID)
        ringing = false
        changed()
    }

    private fun setVolume(volume: Int) {
        runCatching { audio.setStreamVolume(AudioManager.STREAM_ALARM, volume, 0) }
    }

    private fun play(): MediaPlayer? {
        val player = MediaPlayer()
        return runCatching {
            val tone = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
                ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
            player.setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_ALARM)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build(),
            )
            player.setDataSource(context, tone)
            player.isLooping = true
            player.prepare()
            player.start()
            player
        }.getOrElse {
            player.release()
            null
        }
    }

    private fun notice(): Notification {
        val stop = PendingIntent.getService(
            context,
            0,
            Intent(context, LinkService::class.java).setAction(LinkService.STOP_RINGING),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.status)
            .setContentTitle("A PC is ringing this phone")
            .setContentText("Tap to stop")
            .setContentIntent(stop)
            .setDeleteIntent(stop)
            .addAction(Notification.Action.Builder(null, "Stop", stop).build())
            .setOngoing(true)
            .build()
    }

    private companion object {
        const val CHANNEL = "ring"
        const val ID = 2
        const val LONGEST_RING = 60_000L
    }
}
