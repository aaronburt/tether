package dev.tether.app

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.MediaCodec
import android.media.MediaCodecInfo.CodecProfileLevel
import android.media.MediaFormat
import android.media.projection.MediaProjection
import kotlin.concurrent.thread

fun hasSoundAccess(context: Context): Boolean =
    context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

class SoundSource private constructor(
    private val record: AudioRecord,
    private val codec: MediaCodec,
    private val wanted: () -> Boolean,
    private val send: (List<ByteArray>) -> Unit,
    private val audible: () -> Unit,
    private val failed: (SoundSource) -> Unit,
) {
    @Volatile
    private var open = true
    private val block = ByteArray(BLOCK_BYTES)
    private val info = MediaCodec.BufferInfo()
    private val packets = mutableListOf<ByteArray>()
    private var silentBlocks = 0
    private var encoded = 0L
    private val worker = thread(name = "tether-screen-sound") { work() }

    fun close() {
        open = false
        runCatching { record.stop() }
        worker.join()
        record.release()
        runCatching { codec.stop() }
        codec.release()
    }

    private fun work() {
        runCatching {
            while (open && readBlock()) {
                silentBlocks = if (block.all { it == SILENCE }) silentBlocks + 1 else 0
                if (silentBlocks <= SILENT_BLOCKS_SENT && wanted()) {
                    if (silentBlocks == 0) audible()
                    encode()
                } else {
                    packets.clear()
                }
            }
        }
        if (open) failed(this)
    }

    private fun readBlock(): Boolean {
        var filled = 0
        while (filled < block.size) {
            val count = record.read(block, filled, block.size - filled)
            if (count <= 0) return false
            filled += count
        }
        return true
    }

    private fun encode() {
        val index = codec.dequeueInputBuffer(INPUT_WAIT_US)
        if (index >= 0) {
            checkNotNull(codec.getInputBuffer(index)).put(block)
            val at = encoded * FRAMES_PER_PACKET * 1_000_000 / RATE
            codec.queueInputBuffer(index, 0, block.size, at, 0)
            encoded++
        }
        while (true) {
            val output = codec.dequeueOutputBuffer(info, 0)
            if (output == MediaCodec.INFO_TRY_AGAIN_LATER) return
            if (output < 0) continue
            val packet = ByteArray(info.size)
            checkNotNull(codec.getOutputBuffer(output)).apply { position(info.offset) }.get(packet)
            codec.releaseOutputBuffer(output, false)
            keep(packet, info.flags)
        }
    }

    private fun keep(packet: ByteArray, flags: Int) {
        if (flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
            check(packet.take(HEADER.size) == HEADER)
            return
        }
        if (packet.isEmpty() || packet.size > MAX_PACKET_BYTES) return
        packets += packet
        if (packets.size == PACKETS_PER_MESSAGE) {
            send(packets.toList())
            packets.clear()
        }
    }

    companion object {
        const val RATE = 48_000
        const val CHANNELS = 2
        const val FRAMES_PER_PACKET = 1_024
        val HEADER = listOf<Byte>(0x11, 0x90.toByte())
        private const val BIT_RATE = 128_000
        private const val BLOCK_BYTES = FRAMES_PER_PACKET * CHANNELS * Short.SIZE_BYTES
        private const val BUFFERED_BLOCKS = 8
        private const val PACKETS_PER_MESSAGE = 2
        private const val MAX_PACKET_BYTES = 1_536
        private const val SILENT_BLOCKS_SENT = 24
        private const val SILENCE: Byte = 0
        private const val INPUT_WAIT_US = 20_000L
        private const val MIME = MediaFormat.MIMETYPE_AUDIO_AAC

        fun open(
            projection: MediaProjection,
            wanted: () -> Boolean,
            send: (List<ByteArray>) -> Unit,
            audible: () -> Unit,
            failed: (SoundSource) -> Unit,
        ): SoundSource? {
            val record = runCatching { recorder(projection) }.getOrNull() ?: return null
            val codec = runCatching { encoder() }.getOrNull()
            val started = codec != null && runCatching {
                record.startRecording()
                check(record.recordingState == AudioRecord.RECORDSTATE_RECORDING)
            }.isSuccess
            if (!started) {
                record.release()
                codec?.release()
                return null
            }
            return SoundSource(record, codec, wanted, send, audible, failed)
        }

        @SuppressLint("MissingPermission")
        private fun recorder(projection: MediaProjection): AudioRecord = AudioRecord.Builder()
            .setAudioPlaybackCaptureConfig(
                AudioPlaybackCaptureConfiguration.Builder(projection)
                    .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                    .addMatchingUsage(AudioAttributes.USAGE_GAME)
                    .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                    .build(),
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setSampleRate(RATE)
                    .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
                    .build(),
            )
            .setBufferSizeInBytes(BLOCK_BYTES * BUFFERED_BLOCKS)
            .build()

        private fun encoder(): MediaCodec {
            val codec = MediaCodec.createEncoderByType(MIME)
            return runCatching {
                val format = MediaFormat.createAudioFormat(MIME, RATE, CHANNELS).apply {
                    setInteger(MediaFormat.KEY_AAC_PROFILE, CodecProfileLevel.AACObjectLC)
                    setInteger(MediaFormat.KEY_BIT_RATE, BIT_RATE)
                    setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, BLOCK_BYTES)
                }
                codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                codec.start()
                codec
            }.onFailure { codec.release() }.getOrThrow()
        }
    }
}
