package dev.tether.app

import android.graphics.Bitmap
import android.graphics.PixelFormat
import android.media.Image
import android.media.ImageReader
import android.os.Handler
import android.os.SystemClock
import java.io.ByteArrayOutputStream

class PictureSource(
    override val width: Int,
    override val height: Int,
    handler: Handler,
    private val adaptive: ScreenStream.AdaptiveEncoder,
    private val budget: ScreenStream.ChunkBudget,
    private val send: (Int, Int, ByteArray) -> Boolean,
    private val sizeChanged: () -> Unit,
    private val failed: () -> Unit,
) : ScreenSource {
    private val reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 2)
    private val jpegBuffer = ByteArrayOutputStream(128 * 1024)
    private var scratchBitmap: Bitmap? = null
    private var lastFrameAt = 0L

    override val surface get() = checkNotNull(reader.surface)

    init {
        reader.setOnImageAvailableListener(::onFrameAvailable, handler)
    }

    override fun close() {
        reader.setOnImageAvailableListener(null, null)
        reader.close()
        scratchBitmap?.recycle()
        scratchBitmap = null
    }

    private fun onFrameAvailable(reader: ImageReader) {
        val image = runCatching { reader.acquireLatestImage() }.getOrNull() ?: return
        try {
            val now = SystemClock.elapsedRealtime()
            if (now - lastFrameAt < ScreenStream.FRAME_INTERVAL_MS) return
            lastFrameAt = now
            val changed = if (sendImage(image, now)) {
                adaptive.recordSent(budget.pressure())
            } else {
                adaptive.recordDrop()
            }
            if (changed) sizeChanged()
        } catch (_: Exception) {
            failed()
        } finally {
            image.close()
        }
    }

    private fun sendImage(image: Image, now: Long): Boolean {
        val jpeg = encode(image) ?: return false
        val chunks = ScreenStream.chunksFor(jpeg.size)
        return chunks in 1..ScreenStream.MAX_CHUNKS &&
            budget.tryConsume(chunks, now) &&
            send(image.width, image.height, jpeg)
    }

    private fun encode(image: Image): ByteArray? {
        val plane = image.planes[0]
        val rowPadding = plane.rowStride - plane.pixelStride * image.width
        val bitmapWidth = image.width + (rowPadding / plane.pixelStride).coerceAtLeast(0)
        val full = scratchBitmap?.takeIf {
            !it.isRecycled && it.width == bitmapWidth && it.height == image.height
        } ?: Bitmap.createBitmap(bitmapWidth, image.height, Bitmap.Config.ARGB_8888).also {
            scratchBitmap?.recycle()
            scratchBitmap = it
        }
        plane.buffer.rewind()
        full.copyPixelsFromBuffer(plane.buffer)
        if (bitmapWidth == image.width) return encodeFitting(full)
        val cropped = Bitmap.createBitmap(full, 0, 0, image.width, image.height)
        return try {
            encodeFitting(cropped)
        } finally {
            cropped.recycle()
        }
    }

    private fun encodeFitting(bitmap: Bitmap): ByteArray? {
        for (index in adaptive.qualityIndex until ScreenStream.QUALITY_LADDER.size) {
            jpegBuffer.reset()
            val quality = ScreenStream.QUALITY_LADDER[index]
            if (!bitmap.compress(Bitmap.CompressFormat.JPEG, quality, jpegBuffer)) return null
            if (jpegBuffer.size() <= ScreenStream.MAX_FRAME_BYTES) return jpegBuffer.toByteArray()
        }
        return null
    }
}
