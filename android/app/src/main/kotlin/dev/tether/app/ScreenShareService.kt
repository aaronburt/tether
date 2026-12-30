package dev.tether.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.Looper
import android.os.SystemClock
import android.util.DisplayMetrics
import android.view.WindowManager
import uniffi.tether_core.ScreenStatus
import java.io.ByteArrayOutputStream
import java.util.concurrent.atomic.AtomicBoolean

class ScreenShareService : Service() {
    private val links get() = (application as TetherApp).links
    private val choices get() = (application as TetherApp).choices
    private val mainHandler = Handler(Looper.getMainLooper())
    private var captureThread: HandlerThread? = null
    private var captureHandler: Handler? = null
    private var projection: MediaProjection? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var scratchBitmap: Bitmap? = null
    private val jpegBuffer = ByteArrayOutputStream(128 * 1024)
    private val budget = ScreenStream.ChunkBudget()
    private val adaptive = ScreenStream.AdaptiveEncoder()
    private val stopping = AtomicBoolean(false)
    private var sessionReady = false
    private var targetPcId: String? = null
    private var width = 0
    private var height = 0
    private var densityDpi = 160
    private var capturedWidth = 0
    private var capturedHeight = 0
    private var lastFrameAt = 0L
    private var frameId = 0

    private val projectionCallback = object : MediaProjection.Callback() {
        override fun onStop() {
            stopCleanly(ScreenStatus.IDLE)
        }

        override fun onCapturedContentResize(width: Int, height: Int) {
            if (stopping.get() || width < 2 || height < 2) return
            capturedWidth = width
            capturedHeight = height
            scheduleResize()
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_DISMISS_REQUEST -> {
                cancelRequestNotification(this)
                links.screenDenied(intent.getStringExtra(EXTRA_PC_ID))
                if (!sessionReady) stopSelf()
                return START_NOT_STICKY
            }

            ACTION_STOP -> {
                stopCleanly(ScreenStatus.IDLE)
                return START_NOT_STICKY
            }
        }
        cancelRequestNotification(this)
        if (!choices.allowScreen) {
            links.screenStopped(intent?.getStringExtra(EXTRA_PC_ID), ScreenStatus.IDLE)
            OwnScreens.hideFromCapture(false)
            stopSelf()
            return START_NOT_STICKY
        }
        val resultCode = intent?.getIntExtra(EXTRA_RESULT_CODE, 0) ?: 0
        val data = if (Build.VERSION.SDK_INT >= 33) {
            intent?.getParcelableExtra(EXTRA_DATA, Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(EXTRA_DATA)
        }
        val pcId = intent?.getStringExtra(EXTRA_PC_ID)
        if (data == null || resultCode == 0) {
            links.screenStopped(pcId, ScreenStatus.DENIED)
            OwnScreens.hideFromCapture(false)
            stopSelf()
            return START_NOT_STICKY
        }

        startForeground(
            NOTIFICATION_ID,
            ongoingNotification(),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
        )
        if (sessionReady) {
            stopCleanly(ScreenStatus.IDLE)
            return START_NOT_STICKY
        }
        sessionReady = true
        stopping.set(false)
        targetPcId = pcId
        adaptive.reset()
        budget.reset(SystemClock.elapsedRealtime())
        frameId = 0

        val manager = getSystemService(MediaProjectionManager::class.java)
        val mediaProjection = runCatching {
            manager.getMediaProjection(resultCode, data)
        }.getOrNull()
        if (mediaProjection == null) {
            stopCleanly(ScreenStatus.DENIED)
            return START_NOT_STICKY
        }
        projection = mediaProjection
        mediaProjection.registerCallback(projectionCallback, mainHandler)

        val thread = HandlerThread("tether-screen-capture").apply { start() }
        captureThread = thread
        captureHandler = Handler(thread.looper)
        active = true
        activePcId = pcId
        onStateChange?.invoke()

        val (rawW, rawH, dpi) = currentDisplaySize()
        capturedWidth = rawW
        capturedHeight = rawH
        densityDpi = dpi
        captureHandler?.post { recreateDisplay(rawW, rawH, dpi) }
        return START_NOT_STICKY
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (stopping.get() || virtualDisplay == null) return
        val (rawW, rawH, dpi) = currentDisplaySize()
        capturedWidth = rawW
        capturedHeight = rawH
        densityDpi = dpi
        scheduleResize()
    }

    private fun scheduleResize() {
        val (nextW, nextH) = ScreenStream.fitSize(capturedWidth, capturedHeight, adaptive.maxSide)
        if (nextW == width && nextH == height) return
        captureHandler?.post { recreateDisplay(capturedWidth, capturedHeight, densityDpi) }
    }

    private fun currentDisplaySize(): Triple<Int, Int, Int> {
        val wm = getSystemService(WindowManager::class.java)
        val dpi = resources.displayMetrics.densityDpi
        val (rawW, rawH) = if (Build.VERSION.SDK_INT >= 30) {
            val bounds = wm.maximumWindowMetrics.bounds
            bounds.width() to bounds.height()
        } else {
            val metrics = DisplayMetrics()
            @Suppress("DEPRECATION")
            wm.defaultDisplay.getRealMetrics(metrics)
            metrics.widthPixels to metrics.heightPixels
        }
        return Triple(rawW.coerceAtLeast(2), rawH.coerceAtLeast(2), dpi)
    }

    private fun recreateDisplay(rawW: Int, rawH: Int, dpi: Int) {
        if (stopping.get()) return
        val mediaProjection = projection ?: return
        val handler = captureHandler ?: return
        val (nextW, nextH) = ScreenStream.fitSize(rawW, rawH, adaptive.maxSide)
        width = nextW
        height = nextH
        densityDpi = dpi

        runCatching { virtualDisplay?.release() }
        runCatching { imageReader?.close() }
        scratchBitmap?.recycle()
        scratchBitmap = null

        val reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 2)
        reader.setOnImageAvailableListener(::onFrameAvailable, handler)
        imageReader = reader
        virtualDisplay = mediaProjection.createVirtualDisplay(
            "TetherScreen",
            width,
            height,
            densityDpi,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            reader.surface,
            null,
            handler,
        )
        links.screenLive(targetPcId, width, height)
    }

    private fun onFrameAvailable(reader: ImageReader) {
        if (stopping.get() || !choices.allowScreen) return
        val image = runCatching { reader.acquireLatestImage() }.getOrNull() ?: return
        try {
            val now = SystemClock.elapsedRealtime()
            if (now - lastFrameAt < ScreenStream.FRAME_INTERVAL_MS) return
            lastFrameAt = now

            val plane = image.planes[0]
            val buffer = plane.buffer
            val pixelStride = plane.pixelStride
            val rowStride = plane.rowStride
            val rowPadding = rowStride - pixelStride * image.width
            val bitmapWidth = image.width + (rowPadding / pixelStride).coerceAtLeast(0)
            val full = scratchBitmap?.takeIf {
                !it.isRecycled && it.width == bitmapWidth && it.height == image.height
            } ?: Bitmap.createBitmap(bitmapWidth, image.height, Bitmap.Config.ARGB_8888).also {
                scratchBitmap?.recycle()
                scratchBitmap = it
            }
            buffer.rewind()
            full.copyPixelsFromBuffer(buffer)
            val frameBitmap = if (bitmapWidth == image.width) {
                full
            } else {
                Bitmap.createBitmap(full, 0, 0, image.width, image.height)
            }
            val jpeg = try {
                encodeFitting(frameBitmap)
            } finally {
                if (frameBitmap !== full) frameBitmap.recycle()
            } ?: run {
                if (adaptive.recordDrop()) scheduleResize()
                return
            }

            val chunks = ScreenStream.chunksFor(jpeg.size)
            if (chunks <= 0 || chunks > ScreenStream.MAX_CHUNKS) {
                if (adaptive.recordDrop()) scheduleResize()
                return
            }
            if (!budget.tryConsume(chunks, now)) {
                if (adaptive.recordDrop()) scheduleResize()
                return
            }
            val nextId = frameId++
            val sent = links.sendScreenFrame(
                pcId = targetPcId,
                frameId = nextId.toUInt(),
                width = image.width.toUShort(),
                height = image.height.toUShort(),
                jpeg = jpeg,
            )
            if (!sent) {
                if (adaptive.recordDrop()) scheduleResize()
                return
            }
            if (adaptive.recordSent(budget.pressure())) {
                scheduleResize()
            }
        } catch (_: Exception) {
            if (!stopping.get()) stopCleanly(ScreenStatus.IDLE)
        } finally {
            image.close()
        }
    }

    private fun encodeFitting(bitmap: Bitmap): ByteArray? {
        for (index in adaptive.qualityIndex until ScreenStream.QUALITY_LADDER.size) {
            jpegBuffer.reset()
            val quality = ScreenStream.QUALITY_LADDER[index]
            if (!bitmap.compress(Bitmap.CompressFormat.JPEG, quality, jpegBuffer)) return null
            if (jpegBuffer.size() <= ScreenStream.MAX_FRAME_BYTES) {
                return jpegBuffer.toByteArray()
            }
        }
        return null
    }

    private fun stopCleanly(finalStatus: ScreenStatus) {
        if (!stopping.compareAndSet(false, true)) return
        val pcId = targetPcId
        active = false
        activePcId = null
        mainHandler.post {
            runCatching { virtualDisplay?.release() }
            virtualDisplay = null
            runCatching { imageReader?.close() }
            imageReader = null
            runCatching {
                projection?.unregisterCallback(projectionCallback)
                projection?.stop()
            }
            projection = null
            OwnScreens.hideFromCapture(false)
            captureHandler?.post {
                scratchBitmap?.recycle()
                scratchBitmap = null
            }
            captureThread?.quitSafely()
            captureThread = null
            captureHandler = null
            links.screenStopped(pcId, finalStatus)
            onStateChange?.invoke()
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    override fun onDestroy() {
        stopCleanly(ScreenStatus.IDLE)
        super.onDestroy()
    }

    private fun ongoingNotification(): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, "Screen sharing", NotificationManager.IMPORTANCE_LOW),
        )
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val stop = PendingIntent.getService(
            this,
            1,
            Intent(this, ScreenShareService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.status)
            .setContentTitle("Sharing your screen")
            .setContentText("Your paired PC can see your screen until you stop.")
            .setContentIntent(open)
            .setOngoing(true)
            .addAction(Notification.Action.Builder(null, "Stop", stop).build())
            .build()
    }

    companion object {
        private const val CHANNEL_ID = "screen"
        private const val REQUEST_CHANNEL_ID = "screen_request"
        private const val NOTIFICATION_ID = 5
        private const val REQUEST_NOTIFICATION_ID = 6
        private const val ACTION_STOP = "dev.tether.app.STOP_SCREEN"
        private const val ACTION_DISMISS_REQUEST = "dev.tether.app.DISMISS_SCREEN_REQUEST"
        const val ACTION_REQUEST_SCREEN = "dev.tether.app.REQUEST_SCREEN"
        const val EXTRA_PC_ID = "pc_id"
        private const val EXTRA_RESULT_CODE = "result_code"
        private const val EXTRA_DATA = "data"
        private const val REQUEST_TIMEOUT_MS = 60_000L

        @Volatile
        var active: Boolean = false
            private set

        @Volatile
        var activePcId: String? = null
            private set

        @Volatile
        var onStateChange: (() -> Unit)? = null

        fun showRequestNotification(context: Context, pcId: String) {
            val manager = context.getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(
                NotificationChannel(
                    REQUEST_CHANNEL_ID,
                    "Screen share requests",
                    NotificationManager.IMPORTANCE_HIGH,
                ),
            )
            val shareIntent = Intent(context, MainActivity::class.java)
                .setAction(ACTION_REQUEST_SCREEN)
                .putExtra(EXTRA_PC_ID, pcId)
                .addFlags(
                    Intent.FLAG_ACTIVITY_NEW_TASK or
                        Intent.FLAG_ACTIVITY_SINGLE_TOP or
                        Intent.FLAG_ACTIVITY_CLEAR_TOP,
                )
            val share = PendingIntent.getActivity(
                context,
                REQUEST_NOTIFICATION_ID,
                shareIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val dismiss = PendingIntent.getService(
                context,
                REQUEST_NOTIFICATION_ID + 1,
                Intent(context, ScreenShareService::class.java)
                    .setAction(ACTION_DISMISS_REQUEST)
                    .putExtra(EXTRA_PC_ID, pcId),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val notification = Notification.Builder(context, REQUEST_CHANNEL_ID)
                .setSmallIcon(R.drawable.status)
                .setContentTitle("Share your screen?")
                .setContentText("Your paired PC asked to view your screen.")
                .setContentIntent(share)
                .setAutoCancel(true)
                .setTimeoutAfter(REQUEST_TIMEOUT_MS)
                .addAction(Notification.Action.Builder(null, "Share", share).build())
                .addAction(Notification.Action.Builder(null, "Dismiss", dismiss).build())
                .build()
            manager.notify(REQUEST_NOTIFICATION_ID, notification)
        }

        fun cancelRequestNotification(context: Context) {
            context.getSystemService(NotificationManager::class.java)
                .cancel(REQUEST_NOTIFICATION_ID)
        }

        fun start(context: Context, resultCode: Int, data: Intent, pcId: String?) {
            val intent = Intent(context, ScreenShareService::class.java)
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_DATA, data)
            if (pcId != null) intent.putExtra(EXTRA_PC_ID, pcId)
            OwnScreens.hideFromCapture(true)
            context.startForegroundService(intent)
        }

        fun stop(context: Context) {
            cancelRequestNotification(context)
            if (!active) return
            context.startService(Intent(context, ScreenShareService::class.java).setAction(ACTION_STOP))
        }
    }
}
