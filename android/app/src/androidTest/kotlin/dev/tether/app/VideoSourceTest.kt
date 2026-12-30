package dev.tether.app

import android.app.Presentation
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import android.view.View
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

@RunWith(AndroidJUnit4::class)
class VideoSourceTest {
    private val pictures = CopyOnWriteArrayList<VideoPicture>()
    private val frames = AtomicInteger()

    @Test
    fun theVideoStartsWithAKeyPictureAndShowsWhatWasDrawn() {
        val source = open(answering = true)
        try {
            paint(source, List(30) { Color.RED } + List(30) { Color.BLUE })
            await("the pictures") { pictures.size >= 20 }
        } finally {
            source.close()
        }
        assertTrue(pictures.first().key)
        assertEquals(pictures.indices.map { it.toUInt() }, pictures.map { it.frame })
        assertTrue(pictures.all { it.width == source.width && it.height == source.height })
        assertTrue(source.height in 1000..1600 && source.width < source.height)
        val shown = decode(source)
        assertTrue("red first, was ${shown.first()}", shown.first().let { (blue, red) -> red > blue + 60 })
        assertTrue("blue last, was ${shown.last()}", shown.last().let { (blue, red) -> blue > red + 60 })
    }

    @Test
    fun nothingPilesUpWhenTheDesktopFallsBehindAndItThenSeesTheCurrentScreen() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        var display: VirtualDisplay? = null
        val source = open(answering = false) { changed ->
            display?.surface = changed.surface.takeUnless { changed.holding }
        }
        display = context.getSystemService(DisplayManager::class.java).createVirtualDisplay(
            "tether-test-screen",
            source.width,
            source.height,
            240,
            source.surface,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_PRESENTATION or
                DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY,
        )
        lateinit var screen: FlashingView
        lateinit var shown: Presentation
        instrumentation.runOnMainSync {
            shown = Presentation(context, display.display)
            screen = FlashingView(shown.context)
            shown.setContentView(screen)
            shown.show()
        }
        try {
            await("the capture to pause") { source.holding }
            val paused = pictures.size
            SystemClock.sleep(2_000)
            val held = pictures.size
            assertTrue("$held pictures, $paused at the pause", held <= paused + LAST_REPEATS)
            SystemClock.sleep(1_000)
            assertEquals(held, pictures.size)
            screen.flashing = false
            SystemClock.sleep(200)
            source.seen(pictures.last().frame)
            await("the video to go on") { pictures.size > held + 1 }
            assertFalse(source.holding)
        } finally {
            instrumentation.runOnMainSync { shown.dismiss() }
            display.release()
            source.close()
        }
        val last = decode(source).last()
        assertTrue("blue last, was $last", last.let { (blue, red) -> blue > red + 60 })
    }

    @Test
    fun videoUsesLessDataThanPictures() {
        val video = open(answering = true)
        val videoBytes = try {
            scroll(video)
            pictures.sumOf { it.data.size.toLong() }
        } finally {
            video.close()
        }
        val thread = HandlerThread("pictures").apply { start() }
        val jpegBytes = AtomicLong()
        val jpegs = AtomicInteger()
        val stills = PictureSource(
            498,
            1080,
            Handler(thread.looper),
            ScreenStream.AdaptiveEncoder(),
            ScreenStream.ChunkBudget(),
            send = { _, _, jpeg ->
                jpegBytes.addAndGet(jpeg.size.toLong())
                jpegs.incrementAndGet()
                true
            },
            sizeChanged = {},
            failed = {},
        )
        try {
            scroll(stills)
        } finally {
            Handler(thread.looper).post { stills.close() }
            thread.quitSafely()
        }
        Log.i(
            "TetherScreenData",
            "video ${pictures.size} frames $videoBytes bytes ${video.width}x${video.height}, " +
                "pictures ${jpegs.get()} frames ${jpegBytes.get()} bytes ${stills.width}x${stills.height}",
        )
        assertTrue(pictures.size > 10 && jpegs.get() > 10)
        assertTrue("$videoBytes of ${jpegBytes.get()}", videoBytes < jpegBytes.get())
    }

    @Test
    fun thePaceFollowsHowLateTheDesktopIs() {
        val pace = ScreenStream.VideoPace()
        val start = pace.bitRate
        pace.sent(1u, 0)
        assertFalse(pace.isBehind(399))
        assertTrue(pace.isBehind(400))
        assertTrue(pace.hasCaughtUp(199))
        assertFalse(pace.hasCaughtUp(200))
        assertTrue(pace.seen(1u, 40))
        assertTrue(pace.bitRate > start)
        assertFalse(pace.isBehind(10_000))
        assertTrue(pace.hasCaughtUp(10_000))
        assertFalse(pace.seen(1u, 60))

        val raised = pace.bitRate
        pace.sent(2u, 2_000)
        pace.sent(3u, 2_010)
        assertFalse(pace.isBehind(2_439))
        assertTrue(pace.isBehind(2_440))
        assertTrue(pace.seen(3u, 2_400))
        assertTrue(pace.bitRate < raised)
        assertFalse(pace.isBehind(10_000))

        var now = 10_000L
        repeat(40) {
            pace.sent(10u + it.toUInt(), now)
            pace.seen(10u + it.toUInt(), now + 900)
            now += 2_000
        }
        assertEquals(ScreenStream.VideoPace.MIN_BIT_RATE, pace.bitRate)
        repeat(40) {
            pace.sent(100u + it.toUInt(), now)
            pace.seen(100u + it.toUInt(), now + 40)
            now += 4_000
        }
        assertEquals(ScreenStream.VideoPace.MAX_BIT_RATE, pace.bitRate)
        pace.reset()
        assertEquals(start, pace.bitRate)
    }

    @Test
    fun videoSizesKeepTheShapeAndTheStepsOfTheEncoder() {
        assertEquals(720 to 1600, ScreenStream.alignedSize(1080, 2400, 1600, 2, 2))
        assertEquals(1600 to 720, ScreenStream.alignedSize(2400, 1080, 1600, 2, 2))
        assertEquals(736 to 1600, ScreenStream.alignedSize(1080, 2340, 1600, 16, 16))
        assertEquals(320 to 640, ScreenStream.alignedSize(320, 640, 1600, 16, 16))
        assertEquals(16 to 16, ScreenStream.alignedSize(1, 1, 1600, 16, 16))
    }

    private class FlashingView(context: Context) : View(context) {
        @Volatile
        var flashing = true
        private var red = false

        override fun onDraw(canvas: Canvas) {
            red = flashing && !red
            canvas.drawColor(if (red) Color.RED else Color.BLUE)
            postInvalidateOnAnimation()
        }
    }

    private fun open(answering: Boolean, holdingChanged: (VideoSource) -> Unit = {}): VideoSource {
        lateinit var source: VideoSource
        val opened = VideoSource.open(
            1080,
            2340,
            ScreenStream.VideoPace(),
            nextFrame = { frames.getAndIncrement().toUInt() },
            send = { picture ->
                pictures.add(picture)
                if (answering) source.seen(picture.frame)
                true
            },
            holdingChanged = holdingChanged,
            ended = { _, _ -> },
        )
        assertNotNull(opened)
        source = opened!!
        return source
    }

    private fun paint(source: ScreenSource, colors: List<Int>) = colors.forEach { color ->
        draw(source.surface) { it.drawColor(color) }
    }

    private fun scroll(source: ScreenSource) {
        val paint = Paint().apply {
            isAntiAlias = true
            textSize = source.height / 60f
        }
        repeat(90) { step ->
            draw(source.surface) { canvas ->
                canvas.drawColor(Color.WHITE)
                for (row in 0..70) {
                    val y = row * paint.textSize * 1.3f - step * source.height / 300f
                    paint.color = if (row % 5 == 0) Color.rgb(20, 90, 200) else Color.DKGRAY
                    canvas.drawText("Row $row of a list that scrolls while it is shared", 12f, y, paint)
                }
            }
        }
    }

    private fun draw(surface: Surface, content: (Canvas) -> Unit) {
        val canvas = surface.lockHardwareCanvas()
        try {
            content(canvas)
        } finally {
            surface.unlockCanvasAndPost(canvas)
        }
        SystemClock.sleep(33)
    }

    private fun decode(source: VideoSource): List<Pair<Int, Int>> {
        val decoder = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        val shown = mutableListOf<Pair<Int, Int>>()
        try {
            decoder.configure(
                MediaFormat.createVideoFormat(
                    MediaFormat.MIMETYPE_VIDEO_AVC,
                    source.width,
                    source.height,
                ),
                null,
                null,
                0,
            )
            decoder.start()
            val info = MediaCodec.BufferInfo()
            fun drain(wait: Long) {
                var index = decoder.dequeueOutputBuffer(info, wait)
                while (index >= 0 || index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    if (index >= 0) {
                        decoder.getOutputImage(index)?.use { image ->
                            shown.add(middle(image.planes[1]) to middle(image.planes[2]))
                        }
                        decoder.releaseOutputBuffer(index, false)
                    }
                    index = decoder.dequeueOutputBuffer(info, wait)
                }
            }
            for ((order, picture) in pictures.withIndex()) {
                var index = decoder.dequeueInputBuffer(5_000)
                while (index < 0) {
                    drain(5_000)
                    index = decoder.dequeueInputBuffer(5_000)
                }
                decoder.getInputBuffer(index)!!.put(picture.data)
                decoder.queueInputBuffer(index, 0, picture.data.size, order * 33_000L, 0)
                drain(0)
            }
            drain(500_000)
        } finally {
            decoder.release()
        }
        assertTrue(shown.isNotEmpty())
        return shown
    }

    private fun middle(plane: android.media.Image.Plane): Int {
        val rows = plane.buffer.limit() / plane.rowStride
        return plane.buffer.get(rows / 2 * plane.rowStride + plane.rowStride / 4 / plane.pixelStride * plane.pixelStride)
            .toInt() and 0xff
    }

    private fun await(what: String, condition: () -> Boolean) {
        val limit = SystemClock.elapsedRealtime() + 15_000
        while (!condition()) {
            assertTrue("waited for $what", SystemClock.elapsedRealtime() < limit)
            SystemClock.sleep(20)
        }
    }

    private companion object {
        const val LAST_REPEATS = 15
    }
}
