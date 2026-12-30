package dev.tether.app

import android.app.NotificationManager
import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.VolumeProvider
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Handler
import android.os.Looper
import android.util.Base64
import uniffi.tether_core.MediaAction
import uniffi.tether_core.MediaState

internal fun mediaActions(playing: Boolean, flags: Long, volume: Boolean) = buildList<MediaAction> {
    fun supports(action: Long) = flags and action != 0L
    if (playing && supports(PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE)) {
        add(MediaAction.PAUSE)
    }
    if (!playing && supports(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PLAY_PAUSE)) {
        add(MediaAction.PLAY)
    }
    if (supports(PlaybackState.ACTION_SKIP_TO_PREVIOUS)) add(MediaAction.PREVIOUS)
    if (supports(PlaybackState.ACTION_SKIP_TO_NEXT)) add(MediaAction.NEXT)
    if (volume) {
        add(MediaAction.VOLUME_DOWN)
        add(MediaAction.VOLUME_UP)
    }
}

internal class MediaMonitor(
    private val context: Context,
    private val choices: Choices,
    private val changed: (MediaState?) -> Unit,
) {
    private val sessions = context.getSystemService(MediaSessionManager::class.java)
    private val notifications = context.getSystemService(NotificationManager::class.java)
    private val listener = ComponentName(context, NotificationForwarder::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private var watching = false
    private var players = emptyList<MediaController>()
    private var selected: MediaController? = null
    private var session = 0u
    @Volatile
    var current: MediaState? = null
        private set

    private val sessionsChanged = MediaSessionManager.OnActiveSessionsChangedListener {
        refreshSessions()
    }

    private val callback = object : MediaController.Callback() {
        override fun onMetadataChanged(metadata: MediaMetadata?) = refresh(metadataChanged = true)
        override fun onPlaybackStateChanged(state: PlaybackState?) = refresh()
        override fun onAudioInfoChanged(info: MediaController.PlaybackInfo) = refresh()
        override fun onSessionDestroyed() = refreshSessions()
    }

    private fun allowed() = choices.allowMedia && notifications.isNotificationListenerAccessGranted(listener)

    fun start() {
        if (watching) return
        try {
            if (!allowed()) return
            sessions.addOnActiveSessionsChangedListener(sessionsChanged, listener, handler)
            watching = true
            refreshSessions()
        } catch (_: SecurityException) {
            stop()
        }
    }

    fun stop() {
        if (!watching) return
        watching = false
        runCatching { sessions.removeOnActiveSessionsChangedListener(sessionsChanged) }
        players.forEach { it.unregisterCallback(callback) }
        players = emptyList()
        selected = null
        publish(null)
    }

    private fun refreshSessions() {
        if (!watching) return
        try {
            val active = sessions.getActiveSessions(listener)
            val old = players.associateBy { it.sessionToken }.toMutableMap()
            players = active.map { player ->
                old.remove(player.sessionToken) ?: player.also { it.registerCallback(callback, handler) }
            }
            old.values.forEach { it.unregisterCallback(callback) }
            refresh()
        } catch (_: SecurityException) {
            stop()
        }
    }

    private fun refresh(metadataChanged: Boolean = false) {
        if (!watching) return
        try {
            if (!allowed()) return stop()
            val candidates = players.mapNotNull { player -> player.playbackState?.let { player to it } }
            val target = candidates.firstOrNull { (_, state) -> state.isPlaying() }
                ?: candidates.firstOrNull { (_, state) -> state.state == PlaybackState.STATE_PAUSED }
            if (target == null) {
                selected = null
                return publish(null)
            }
            val (player, playback) = target
            val playing = playback.isPlaying()
            val volume = when (player.playbackInfo.volumeControl) {
                VolumeProvider.VOLUME_CONTROL_ABSOLUTE, VolumeProvider.VOLUME_CONTROL_RELATIVE -> true
                else -> false
            }
            val actions = mediaActions(playing, playback.actions, volume)
            val previous = current
            if (player !== selected) {
                selected = player
                session = if (session == UInt.MAX_VALUE) 1u else session + 1u
            } else if (!metadataChanged && previous != null) {
                return publish(previous.copy(playing = playing, actions = actions))
            }
            val description = runCatching { player.metadata?.description }.getOrNull()
            val app = runCatching {
                val manager = context.packageManager
                manager.getApplicationLabel(manager.getApplicationInfo(player.packageName, 0)).toString()
            }.getOrNull().orEmpty().ifBlank { player.packageName }
            publish(
                MediaState(
                    session = session,
                    title = description?.title?.toString().orEmpty(),
                    artist = description?.subtitle?.toString().orEmpty(),
                    app = app,
                    artwork = description?.iconBitmap?.let(::artwork),
                    playing = playing,
                    actions = actions,
                ),
            )
        } catch (_: SecurityException) {
            stop()
        }
    }

    fun control(requested: UInt, action: MediaAction) {
        refreshSessions()
        val player = selected ?: return
        val state = current ?: return
        if (state.session != requested || action !in state.actions) return
        try {
            when (action) {
                MediaAction.PLAY -> player.transportControls.play()
                MediaAction.PAUSE -> player.transportControls.pause()
                MediaAction.PREVIOUS -> player.transportControls.skipToPrevious()
                MediaAction.NEXT -> player.transportControls.skipToNext()
                MediaAction.VOLUME_DOWN -> player.adjustVolume(AudioManager.ADJUST_LOWER, 0)
                MediaAction.VOLUME_UP -> player.adjustVolume(AudioManager.ADJUST_RAISE, 0)
            }
        } catch (_: SecurityException) {
            stop()
        }
    }

    private fun publish(state: MediaState?) {
        if (state == current) return
        current = state
        changed(state)
    }

    private fun PlaybackState.isPlaying() = when (state) {
        PlaybackState.STATE_PLAYING, PlaybackState.STATE_BUFFERING, PlaybackState.STATE_CONNECTING,
        PlaybackState.STATE_FAST_FORWARDING, PlaybackState.STATE_REWINDING,
        PlaybackState.STATE_SKIPPING_TO_NEXT, PlaybackState.STATE_SKIPPING_TO_PREVIOUS,
        PlaybackState.STATE_SKIPPING_TO_QUEUE_ITEM -> true
        else -> false
    }

    private fun artwork(source: Bitmap): String? = runCatching {
        pngIcon { size ->
            val scale = size.toFloat() / maxOf(source.width, source.height)
            val width = (scale * source.width).toInt().coerceAtLeast(1)
            val height = (scale * source.height).toInt().coerceAtLeast(1)
            Bitmap.createScaledBitmap(source, width, height, true)
        }?.let { Base64.encodeToString(it, Base64.NO_WRAP) }
    }.getOrNull()
}
