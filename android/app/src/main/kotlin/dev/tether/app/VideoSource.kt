package dev.tether.app

import android.media.MediaCodec
import android.media.MediaCodecInfo.CodecCapabilities
import android.media.MediaCodecInfo.EncoderCapabilities
import android.media.MediaFormat
import android.os.Bundle
import android.os.SystemClock
import android.view.Surface
import java.nio.ByteBuffer
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.thread
import kotlin.concurrent.withLock

class VideoPicture(
    val frame: UInt,
    val width: Int,
    val height: Int,
    val key: Boolean,
    val data: ByteArray,
)

class VideoSource private constructor(
    private val codec: MediaCodec,
    override val width: Int,
    override val height: Int,
    override val surface: Surface,
    private val pace: ScreenStream.VideoPace,
    private val nextFrame: () -> UInt,
    private val send: (VideoPicture) -> Boolean,
    private val holdingChanged: (VideoSource) -> Unit,
    private val ended: (VideoSource, Boolean) -> Unit,
) : ScreenSource {
    private val lock = ReentrantLock()
    private val released = lock.newCondition()
    private var open = true
    private var held = false
    private var header = ByteArray(0)
    private val worker = thread(name = "tether-screen-video") { work() }

    override fun seen(frame: UInt) {
        val changed = lock.withLock { pace.seen(frame, SystemClock.elapsedRealtime()) }
        if (changed) applyBitRate()
        reviewHolding()
    }

    val holding: Boolean get() = lock.withLock { held }

    private fun reviewHolding() {
        val changed = lock.withLock {
            val now = SystemClock.elapsedRealtime()
            val before = held
            held = if (held) !pace.hasCaughtUp(now) else pace.isBehind(now)
            if (!held) released.signalAll()
            held != before
        }
        if (changed) holdingChanged(this)
    }

    override fun close() {
        lock.withLock {
            open = false
            released.signalAll()
        }
        if (Thread.currentThread() !== worker) worker.join()
        runCatching { codec.stop() }
        codec.release()
        surface.release()
    }

    private fun work() {
        try {
            val info = MediaCodec.BufferInfo()
            while (awaitRelease()) {
                val index = codec.dequeueOutputBuffer(info, OUTPUT_WAIT_US)
                if (index < 0) continue
                val data = read(codec.getOutputBuffer(index), info)
                codec.releaseOutputBuffer(index, false)
                if (!deliver(data, info.flags)) return ended(this, true)
            }
        } catch (_: IllegalStateException) {
            if (isOpen()) ended(this, false)
        }
    }

    private fun awaitRelease(): Boolean = lock.withLock {
        while (open && held) released.await()
        open
    }

    private fun isOpen() = lock.withLock { open }

    private fun read(buffer: ByteBuffer?, info: MediaCodec.BufferInfo): ByteArray {
        val data = ByteArray(info.size)
        buffer?.position(info.offset)
        buffer?.get(data)
        return data
    }

    private fun deliver(data: ByteArray, flags: Int): Boolean {
        if (flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
            header = data
            return true
        }
        val key = flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
        val whole = if (key) header + data else data
        if (whole.size > ScreenStream.MAX_FRAME_BYTES) {
            lock.withLock { pace.slower(SystemClock.elapsedRealtime()) }
            return false
        }
        if (whole.isEmpty()) return true
        val picture = VideoPicture(nextFrame(), width, height, key, whole)
        lock.withLock { pace.sent(picture.frame, SystemClock.elapsedRealtime()) }
        send(picture)
        reviewHolding()
        return true
    }

    private fun applyBitRate() {
        val change = Bundle()
        change.putInt(
            MediaCodec.PARAMETER_KEY_VIDEO_BITRATE,
            lock.withLock { pace.bitRate },
        )
        runCatching { codec.setParameters(change) }
    }

    companion object {
        private const val OUTPUT_WAIT_US = 50_000L
        private const val KEY_INTERVAL_SECONDS = 3_600
        private const val REPEAT_AFTER_US = 100_000L

        fun open(
            screenWidth: Int,
            screenHeight: Int,
            pace: ScreenStream.VideoPace,
            nextFrame: () -> UInt,
            send: (VideoPicture) -> Boolean,
            holdingChanged: (VideoSource) -> Unit,
            ended: (VideoSource, Boolean) -> Unit,
        ): VideoSource? = ScreenStream.VIDEO_SIDES.firstNotNullOfOrNull { side ->
            openAt(side, screenWidth, screenHeight, pace, nextFrame, send, holdingChanged, ended)
        }

        fun sizeFor(codec: MediaCodec, side: Int, screenWidth: Int, screenHeight: Int): Pair<Int, Int>? {
            val video = codec.codecInfo.getCapabilitiesForType(MIME).videoCapabilities ?: return null
            val (width, height) = ScreenStream.alignedSize(
                screenWidth,
                screenHeight,
                side,
                video.widthAlignment,
                video.heightAlignment,
            )
            return (width to height).takeIf { video.isSizeSupported(width, height) }
        }

        private fun openAt(
            side: Int,
            screenWidth: Int,
            screenHeight: Int,
            pace: ScreenStream.VideoPace,
            nextFrame: () -> UInt,
            send: (VideoPicture) -> Boolean,
            holdingChanged: (VideoSource) -> Unit,
            ended: (VideoSource, Boolean) -> Unit,
        ): VideoSource? {
            val codec = runCatching { MediaCodec.createEncoderByType(MIME) }.getOrNull() ?: return null
            return runCatching {
                val (width, height) = checkNotNull(sizeFor(codec, side, screenWidth, screenHeight))
                codec.configure(
                    format(codec, width, height, pace.bitRate),
                    null,
                    null,
                    MediaCodec.CONFIGURE_FLAG_ENCODE,
                )
                val surface = codec.createInputSurface()
                codec.start()
                VideoSource(codec, width, height, surface, pace, nextFrame, send, holdingChanged, ended)
            }.onFailure { codec.release() }.getOrNull()
        }

        private fun format(codec: MediaCodec, width: Int, height: Int, bitRate: Int): MediaFormat {
            val rates = codec.codecInfo.getCapabilitiesForType(MIME).encoderCapabilities
            return MediaFormat.createVideoFormat(MIME, width, height).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, CodecCapabilities.COLOR_FormatSurface)
                setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709)
                setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED)
                setInteger(MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.COLOR_TRANSFER_SDR_VIDEO)
                setInteger(MediaFormat.KEY_BIT_RATE, bitRate)
                if (rates?.isBitrateModeSupported(EncoderCapabilities.BITRATE_MODE_VBR) == true) {
                    setInteger(MediaFormat.KEY_BITRATE_MODE, EncoderCapabilities.BITRATE_MODE_VBR)
                }
                setInteger(MediaFormat.KEY_FRAME_RATE, ScreenStream.VIDEO_FRAME_RATE)
                setFloat(
                    MediaFormat.KEY_MAX_FPS_TO_ENCODER,
                    ScreenStream.VIDEO_FRAME_RATE.toFloat(),
                )
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, KEY_INTERVAL_SECONDS)
                setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, REPEAT_AFTER_US)
                setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
                setInteger(MediaFormat.KEY_LATENCY, 1)
                setInteger(MediaFormat.KEY_PRIORITY, 0)
            }
        }

        private const val MIME = MediaFormat.MIMETYPE_VIDEO_AVC
    }
}
