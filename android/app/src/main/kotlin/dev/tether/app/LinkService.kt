package dev.tether.app

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.app.WallpaperColors
import android.app.WallpaperManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.database.ContentObserver
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.provider.CallLog
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

class LinkService : Service() {
    private val links get() = (application as TetherApp).links
    private val choices get() = (application as TetherApp).choices
    private val mainHandler = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private val callVersion = AtomicInteger()
    private var callObserver: ContentObserver? = null
    private var colorListener: WallpaperManager.OnColorsChangedListener? = null
    private val wallpaper get() = getSystemService(WallpaperManager::class.java)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startForeground(1, notice(), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        if (intent?.action == STOP_RINGING) links.stopRinging()
        val hasPairings = links.sync().getOrElse { links.hasActiveClients() }
        if (!hasPairings) {
            stopWatchingCalls()
            stopWatchingColors()
            stopSelf()
            return START_NOT_STICKY
        }
        syncCalls()
        links.allowFinding(choices.ringPhone, choices.shareLocation && hasLocationAccess(this))
        watchColors()
        return START_STICKY
    }

    override fun onDestroy() {
        stopWatchingCalls()
        stopWatchingColors()
        worker.shutdown()
        links.stop()
        super.onDestroy()
    }

    private fun syncCalls() {
        if (!choices.shareCalls || !hasPermission(Manifest.permission.READ_CALL_LOG)) {
            stopWatchingCalls()
            return
        }
        if (callObserver == null) {
            val observer = object : ContentObserver(mainHandler) {
                override fun onChange(selfChange: Boolean) {
                    if (callObserver === this) refreshCalls()
                }
            }
            try {
                contentResolver.registerContentObserver(CallLog.Calls.CONTENT_URI, true, observer)
                callObserver = observer
            } catch (denied: SecurityException) {
                stopWatchingCalls()
                return
            }
        }
        refreshCalls()
    }

    private fun refreshCalls() {
        if (worker.isShutdown) return
        val version = callVersion.get()
        worker.execute {
            if (!choices.shareCalls || !hasPermission(Manifest.permission.READ_CALL_LOG)) {
                if (callVersion.get() == version) {
                    links.setCalls(emptyList())
                    mainHandler.post {
                        if (callVersion.get() == version) stopWatchingCalls()
                    }
                }
                return@execute
            }
            val calls = readRecentCalls(this, hasPermission(Manifest.permission.READ_CONTACTS))
            if (callVersion.get() != version) return@execute
            if (choices.shareCalls && hasPermission(Manifest.permission.READ_CALL_LOG)) {
                links.setCalls(calls)
            } else {
                links.setCalls(emptyList())
                mainHandler.post {
                    if (callVersion.get() == version) stopWatchingCalls()
                }
            }
        }
    }

    private fun stopWatchingCalls() {
        callVersion.incrementAndGet()
        callObserver?.let {
            contentResolver.unregisterContentObserver(it)
            callObserver = null
        }
        links.setCalls(emptyList())
    }

    private fun watchColors() {
        if (colorListener != null) return
        var changed = false
        val listener = WallpaperManager.OnColorsChangedListener { colors, which ->
            if (which and WallpaperManager.FLAG_SYSTEM != 0) {
                changed = true
                links.setColors(rgb(colors))
            }
        }
        wallpaper.addOnColorsChangedListener(listener, mainHandler)
        colorListener = listener
        worker.execute {
            val current = wallpaper.getWallpaperColors(WallpaperManager.FLAG_SYSTEM)
                ?: return@execute
            mainHandler.post {
                if (!changed && colorListener === listener) links.setColors(rgb(current))
            }
        }
    }

    private fun stopWatchingColors() {
        colorListener?.let(wallpaper::removeOnColorsChangedListener)
        colorListener = null
    }

    private fun rgb(colors: WallpaperColors?): List<UInt> =
        listOfNotNull(colors?.primaryColor, colors?.secondaryColor, colors?.tertiaryColor)
            .map { it.toArgb().toUInt() and 0xFFFFFFu }

    private fun hasPermission(permission: String) =
        checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun notice(): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Connection", NotificationManager.IMPORTANCE_MIN),
        )
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.status)
            .setContentTitle("Tether is linked to your desktops")
            .setContentIntent(open)
            .setOngoing(true)
            .build()
    }

    companion object {
        private const val CHANNEL = "connection"
        const val STOP_RINGING = "dev.tether.app.STOP_RINGING"

        fun refresh(context: Context) {
            runCatching {
                context.startForegroundService(Intent(context, LinkService::class.java))
            }
        }
    }
}
