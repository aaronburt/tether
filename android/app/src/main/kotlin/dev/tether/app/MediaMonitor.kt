package dev.tether.app

import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.VolumeProvider
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Base64
import uniffi.tether_core.MediaAction
import uniffi.tether_core.MediaProgress
import uniffi.tether_core.MediaState
import uniffi.tether_core.MediaVolume

private val VOLUME_CHANGES = listOf(
    "android.media.VOLUME_CHANGED_ACTION",
    "android.media.STREAM_MUTE_CHANGED_ACTION",
    "android.media.STREAM_DEVICES_CHANGED_ACTION",
)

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
    private val quietPhone: QuietPhone,
    private val changed: (MediaState?) -> Unit,
    private val volumeChanged: (MediaVolume?) -> Unit,
    private val progressChanged: (MediaProgress?) -> Unit,
    private val coverChanged: (UInt, ByteArray?) -> Unit,
) {
    private val sessions = context.getSystemService(MediaSessionManager::class.java)
    private val notifications = context.getSystemService(NotificationManager::class.java)
    private val listener = ComponentName(context, NotificationForwarder::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private var watching = false
    private var players = emptyList<MediaController>()
    private var selected: MediaController? = null
    private var session = 0u
    private var playback: PlaybackState? = null
    private var length = TrackLength(null, live = false)
    @Volatile
    var current: MediaState? = null
        private set

    @Volatile
    var volume: MediaVolume? = null
        private set

    @Volatile
    var cover: ByteArray? = null
        private set

    private val volumeReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) = refresh()
    }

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
            watchVolume()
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
        runCatching { context.unregisterReceiver(volumeReceiver) }
        players.forEach { it.unregisterCallback(callback) }
        players = emptyList()
        selected = null
        publish(null, null)
    }

    private fun watchVolume() {
        val filter = IntentFilter().apply { VOLUME_CHANGES.forEach(::addAction) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.registerReceiver(volumeReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            context.registerReceiver(volumeReceiver, filter)
        }
    }

    fun quietChanged() = refresh()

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

    fun progress(): MediaProgress? =
        playback?.takeIf { current != null }?.let { mediaProgress(session, it, length) }

    private fun refresh(metadataChanged: Boolean = false) {
        if (!watching) return
        try {
            if (!allowed()) return stop()
            val candidates = players.mapNotNull { player -> player.playbackState?.let { player to it } }
            val target = candidates.firstOrNull { (_, state) -> state.isPlaying() }
                ?: candidates.firstOrNull { (_, state) -> state.state == PlaybackState.STATE_PAUSED }
            if (target == null) {
                selected = null
                return publish(null, null)
            }
            val (player, playback) = target
            this.playback = playback
            val playing = playback.isPlaying()
            val output = player.playbackInfo
            val reachable = !(output.isOnThisPhone() && quietPhone.soundIsElsewhere)
            val adjustable = reachable && when (output.volumeControl) {
                VolumeProvider.VOLUME_CONTROL_ABSOLUTE, VolumeProvider.VOLUME_CONTROL_RELATIVE -> true
                else -> false
            }
            val exact = reachable && output.volumeControl == VolumeProvider.VOLUME_CONTROL_ABSOLUTE
            val actions = mediaActions(playing, playback.actions, adjustable)
            val previous = current
            val freshPlayer = player !== selected
            if (freshPlayer) {
                selected = player
                session = if (session == UInt.MAX_VALUE) 1u else session + 1u
            }
            val level = output.takeIf { exact && it.maxVolume > 0 }?.let {
                MediaVolume(
                    session = session,
                    level = it.currentVolume.coerceIn(0, it.maxVolume).toUInt(),
                    max = it.maxVolume.toUInt(),
                )
            }
            if (!freshPlayer && !metadataChanged && previous != null) {
                return publish(previous.copy(playing = playing, actions = actions), level)
            }
            val metadata = runCatching { player.metadata }.getOrNull()
            val description = runCatching { metadata?.description }.getOrNull()
            length = trackLength(metadata)
            cover = mediaCover(metadata)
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
                level,
            )
            coverChanged(session, cover)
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
                MediaAction.VOLUME_DOWN -> player.changeVolume { adjustVolume(AudioManager.ADJUST_LOWER, 0) }
                MediaAction.VOLUME_UP -> player.changeVolume { adjustVolume(AudioManager.ADJUST_RAISE, 0) }
            }
        } catch (_: SecurityException) {
            stop()
        }
    }

    fun setVolume(requested: UInt, level: UInt) {
        refreshSessions()
        val player = selected ?: return
        val range = volume ?: return
        if (range.session != requested || level > range.max) return
        try {
            player.changeVolume { setVolumeTo(level.toInt(), 0) }
        } catch (_: SecurityException) {
            stop()
        }
    }

    fun seek(requested: UInt, position: ULong) {
        refreshSessions()
        val player = selected ?: return
        val now = progress() ?: return
        val end = now.duration ?: return
        if (now.session != requested || !now.canSeek || position > end) return
        try {
            player.transportControls.seekTo(position.toLong())
        } catch (_: SecurityException) {
            stop()
        }
    }

    private fun MediaController.changeVolume(change: MediaController.() -> Unit) {
        if (playbackInfo.isOnThisPhone()) quietPhone.unlessElsewhere { change() } else change()
    }

    private fun MediaController.PlaybackInfo.isOnThisPhone() =
        playbackType == MediaController.PlaybackInfo.PLAYBACK_TYPE_LOCAL

    private fun publish(state: MediaState?, level: MediaVolume?) {
        if (state != current) {
            current = state
            changed(state)
        }
        if (level != volume) {
            volume = level
            volumeChanged(level)
        }
        if (state == null) {
            playback = null
            cover = null
        }
        progressChanged(progress())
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
            source.within(size)
        }?.let { Base64.encodeToString(it, Base64.NO_WRAP) }
    }.getOrNull()
}
