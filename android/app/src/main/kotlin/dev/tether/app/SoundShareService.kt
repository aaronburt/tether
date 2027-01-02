package dev.tether.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import androidx.core.content.IntentCompat

class SoundShareService : Service() {
    private val app get() = application as TetherApp
    private val handler = Handler(Looper.getMainLooper())
    private val giveUp = Runnable(::finish)
    private var projection: MediaProjection? = null
    private var sound: SoundSource? = null

    private val projectionCallback = object : MediaProjection.Callback() {
        override fun onStop() = finish()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val target = intent?.getStringExtra(EXTRA_PC_ID)
        val approval = intent?.let {
            IntentCompat.getParcelableExtra(it, EXTRA_DATA, Intent::class.java)
        }
        if (target == null || approval == null) {
            finish()
            return START_NOT_STICKY
        }
        startForeground(
            NOTIFICATION_ID,
            notice(target),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
        )
        if (!capture(intent.getIntExtra(EXTRA_RESULT_CODE, 0), approval)) {
            finish()
            return START_NOT_STICKY
        }
        running = this
        playOn(target)
        return START_NOT_STICKY
    }

    private fun capture(resultCode: Int, approval: Intent): Boolean {
        release()
        val manager = getSystemService(MediaProjectionManager::class.java)
        val approved = runCatching { manager.getMediaProjection(resultCode, approval) }.getOrNull()
            ?: return false
        projection = approved
        approved.registerCallback(projectionCallback, handler)
        sound = SoundSource.open(
            approved,
            wanted = { true },
            send = { packets -> pcId?.let { app.links.sendPhoneSound(it, packets) } },
            audible = app.quietPhone::start,
            failed = { broken -> handler.post { if (sound === broken) finish() } },
        )
        return sound != null
    }

    private fun playOn(target: String) {
        handler.removeCallbacks(giveUp)
        pcId?.takeIf { it != target }?.let { app.links.playSound(it, false) }
        pcId = target
        app.links.playSound(target, true)
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notice(target))
        SoundTile.refresh()
    }

    private fun release() {
        sound?.close()
        sound = null
        projection?.let {
            it.unregisterCallback(projectionCallback)
            runCatching(it::stop)
        }
        projection = null
    }

    private fun finish() {
        handler.removeCallbacks(giveUp)
        val wasPlaying = running === this
        release()
        if (wasPlaying) {
            running = null
            pcId?.let { app.links.playSound(it, false) }
            pcId = null
            app.quietPhone.end()
            SoundTile.refresh()
        }
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        finish()
        super.onDestroy()
    }

    private fun notice(target: String): Notification {
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "Phone sound", NotificationManager.IMPORTANCE_LOW),
        )
        val choose = PendingIntent.getActivity(
            this,
            0,
            Intent(this, SoundActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val stop = PendingIntent.getService(
            this,
            0,
            Intent(this, SoundShareService::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.status)
            .setContentTitle("Playing sound on ${app.links.nameOf(target)}")
            .setContentText("Only the sound is sent, not your screen.")
            .setContentIntent(choose)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(null, "Play on this phone", stop).build())
            .build()
    }

    companion object {
        private const val CHANNEL = "sound"
        private const val NOTIFICATION_ID = 7
        private const val EXTRA_PC_ID = "pc_id"
        private const val EXTRA_RESULT_CODE = "result_code"
        private const val EXTRA_DATA = "data"
        private const val LINK_PATIENCE_MS = 15_000L

        @Volatile
        private var running: SoundShareService? = null

        @Volatile
        var pcId: String? = null
            private set

        fun start(context: Context, resultCode: Int, approval: Intent, pcId: String) {
            context.startForegroundService(
                Intent(context, SoundShareService::class.java)
                    .putExtra(EXTRA_PC_ID, pcId)
                    .putExtra(EXTRA_RESULT_CODE, resultCode)
                    .putExtra(EXTRA_DATA, approval),
            )
        }

        fun moveTo(pcId: String): Boolean {
            val service = running ?: return false
            service.handler.post { if (running === service) service.playOn(pcId) }
            return true
        }

        fun stop() {
            running?.run { handler.post(::finish) }
        }

        fun linkChanged(changed: String, connected: Boolean) {
            val service = running ?: return
            service.handler.post {
                if (running !== service || pcId != changed) return@post
                service.handler.removeCallbacks(service.giveUp)
                if (!connected) service.handler.postDelayed(service.giveUp, LINK_PATIENCE_MS)
            }
        }
    }
}
