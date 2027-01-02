package dev.tether.app

import android.media.MediaCodec
import android.media.MediaFormat
import org.junit.Assert.assertTrue
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

class HeardSound(private val samples: ShortArray) {
    private val seconds get() = samples.size / 2 / SoundSource.RATE.toDouble()

    private fun strength(side: Int, pitch: Int): Double {
        var across = 0.0
        var up = 0.0
        val count = samples.size / 2
        for (at in 0 until count) {
            val angle = 2 * PI * pitch * at / SoundSource.RATE
            across += samples[at * 2 + side] * cos(angle)
            up += samples[at * 2 + side] * sin(angle)
        }
        return if (count == 0) 0.0 else hypot(across, up) * 2 / count
    }

    fun assertIsTheTone() {
        assertTrue("sound is continuous: $this", seconds > 2.5)
        for ((side, own, other) in listOf(
            Triple(0, TonePlayer.LEFT, TonePlayer.RIGHT),
            Triple(1, TonePlayer.RIGHT, TonePlayer.LEFT),
        )) {
            assertTrue("side $side has its tone: $this", strength(side, own) > 300)
            assertTrue(
                "side $side has only its tone: $this",
                strength(side, other) < strength(side, own) / 10,
            )
        }
    }

    override fun toString() = "%.2f s, left %.0f and %.0f, right %.0f and %.0f".format(
        seconds,
        strength(0, TonePlayer.LEFT),
        strength(0, TonePlayer.RIGHT),
        strength(1, TonePlayer.RIGHT),
        strength(1, TonePlayer.LEFT),
    )

    companion object {
        const val LOG = "TetherSoundData"
        private const val WAIT_US = 100_000L

        fun decode(packets: List<ByteArray>): HeardSound {
            val format = MediaFormat.createAudioFormat(
                MediaFormat.MIMETYPE_AUDIO_AAC,
                SoundSource.RATE,
                SoundSource.CHANNELS,
            )
            format.setByteBuffer("csd-0", ByteBuffer.wrap(SoundSource.HEADER.toByteArray()))
            val codec = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
            val heard = mutableListOf<ShortArray>()
            try {
                codec.configure(format, null, null, 0)
                codec.start()
                val info = MediaCodec.BufferInfo()
                var next = 0
                while (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM == 0) {
                    if (next <= packets.size) {
                        val index = codec.dequeueInputBuffer(WAIT_US)
                        if (index >= 0) {
                            val packet = packets.getOrNull(next++)
                            packet?.let { checkNotNull(codec.getInputBuffer(index)).put(it) }
                            val flags = if (packet == null) MediaCodec.BUFFER_FLAG_END_OF_STREAM else 0
                            codec.queueInputBuffer(index, 0, packet?.size ?: 0, next * 21_333L, flags)
                        }
                    }
                    val output = codec.dequeueOutputBuffer(info, WAIT_US)
                    if (output < 0) continue
                    val samples = ShortArray(info.size / Short.SIZE_BYTES)
                    checkNotNull(codec.getOutputBuffer(output))
                        .order(ByteOrder.LITTLE_ENDIAN)
                        .asShortBuffer()
                        .get(samples)
                    heard += samples
                    codec.releaseOutputBuffer(output, false)
                }
            } finally {
                codec.release()
            }
            return HeardSound(heard.flatMap(ShortArray::asList).toShortArray())
        }
    }
}
