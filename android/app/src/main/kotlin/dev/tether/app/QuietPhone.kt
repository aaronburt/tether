package dev.tether.app

import android.content.Context
import android.media.AudioManager

class QuietPhone(context: Context, private val choices: Choices) {
    private val audio = context.getSystemService(AudioManager::class.java)
    private var asked = false

    @Synchronized
    fun start() {
        if (asked) return
        asked = true
        val silentAlready = audio.isStreamMute(AudioManager.STREAM_MUSIC) ||
            audio.getStreamVolume(AudioManager.STREAM_MUSIC) == 0
        if (silentAlready || !choices.rememberQuiet(true)) return
        adjust(AudioManager.ADJUST_MUTE)
    }

    @Synchronized
    fun end() {
        asked = false
        if (!choices.quietBySharing) return
        adjust(AudioManager.ADJUST_UNMUTE)
        choices.rememberQuiet(false)
    }

    private fun adjust(change: Int) {
        runCatching { audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, change, 0) }
    }
}
