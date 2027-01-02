package dev.tether.app

import android.graphics.Bitmap
import android.media.MediaMetadata
import android.media.session.PlaybackState
import android.os.SystemClock
import java.io.ByteArrayOutputStream
import uniffi.tether_core.MediaProgress

private const val LARGEST_COVER = 45 * 1024
private val COVER_TRIES = listOf(432 to 85, 432 to 70, 320 to 70, 216 to 60)
private val COVER_KEYS = listOf(
    MediaMetadata.METADATA_KEY_ART,
    MediaMetadata.METADATA_KEY_ALBUM_ART,
    MediaMetadata.METADATA_KEY_DISPLAY_ICON,
)

internal data class TrackLength(val millis: Long?, val live: Boolean)

internal fun trackLength(metadata: MediaMetadata?): TrackLength {
    val key = MediaMetadata.METADATA_KEY_DURATION
    val stated = metadata?.takeIf { it.containsKey(key) }?.getLong(key) ?: 0L
    return TrackLength(stated.takeIf { it > 0L }, live = stated < 0L)
}

internal fun mediaProgress(
    session: UInt,
    playback: PlaybackState,
    length: TrackLength,
    now: Long = SystemClock.elapsedRealtime(),
): MediaProgress? {
    if (playback.position < 0L) return null
    val speed = playback.playbackSpeed
    val moving = playback.state == PlaybackState.STATE_PLAYING && speed.isFinite() && speed > 0f
    val since = playback.lastPositionUpdateTime
    val passed = if (moving && since > 0L) (now - since).coerceAtLeast(0L) else 0L
    val end = length.millis ?: Long.MAX_VALUE
    val position = (playback.position + passed * speed.toDouble()).toLong().coerceIn(0L, end)
    return MediaProgress(
        session = session,
        position = position.toULong(),
        duration = length.millis?.toULong(),
        live = length.live,
        rate = if (moving) (speed * 100).toInt().toUInt() else 0u,
        canSeek = length.millis != null && playback.actions and PlaybackState.ACTION_SEEK_TO != 0L,
    )
}

internal fun mediaCover(metadata: MediaMetadata?): ByteArray? = runCatching {
    val source = COVER_KEYS.mapNotNull { metadata?.getBitmap(it) }.maxByOrNull { it.width * it.height }
    source?.let(::coverJpeg)
}.getOrNull()

internal fun coverJpeg(source: Bitmap): ByteArray? = COVER_TRIES.asSequence()
    .map { (side, quality) ->
        ByteArrayOutputStream().also {
            source.within(side).compress(Bitmap.CompressFormat.JPEG, quality, it)
        }.toByteArray()
    }
    .firstOrNull { it.isNotEmpty() && it.size <= LARGEST_COVER }

internal fun Bitmap.within(side: Int): Bitmap {
    val longest = maxOf(width, height)
    if (longest <= side) return this
    val scale = side.toFloat() / longest
    return Bitmap.createScaledBitmap(
        this,
        (scale * width).toInt().coerceAtLeast(1),
        (scale * height).toInt().coerceAtLeast(1),
        true,
    )
}
