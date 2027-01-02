package dev.tether.app

import android.content.Context
import android.media.AudioManager

class QuietPhone(context: Context, private val choices: Choices) {
    private val audio = context.getSystemService(AudioManager::class.java)
    private var asked = false
    internal var changed: () -> Unit = {}
    val soundIsElsewhere: Boolean @Synchronized get() = asked

    @Synchronized
    fun unlessElsewhere(change: () -> Unit) {
        if (!asked) change()
    }

    fun start() {
        if (goQuiet()) changed()
    }

    fun end() {
        if (comeBack()) changed()
    }

    @Synchronized
    private fun goQuiet(): Boolean {
        if (asked) return false
        asked = true
        val silentAlready = audio.isStreamMute(AudioManager.STREAM_MUSIC) ||
            audio.getStreamVolume(AudioManager.STREAM_MUSIC) == 0
        if (!silentAlready && choices.rememberQuiet(true)) adjust(AudioManager.ADJUST_MUTE)
        return true
    }

    @Synchronized
    private fun comeBack(): Boolean {
        val wasAsked = asked
        asked = false
        if (choices.quietBySharing) {
            adjust(AudioManager.ADJUST_UNMUTE)
            choices.rememberQuiet(false)
        }
        return wasAsked
    }

    private fun adjust(change: Int) {
        runCatching { audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, change, 0) }
    }
}
