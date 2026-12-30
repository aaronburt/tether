package dev.tether.app

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.service.notification.StatusBarNotification

class NotificationHold(
    context: Context,
    private val settled: (StatusBarNotification) -> Unit,
) {
    private val handler = Handler(Looper.getMainLooper())
    private val awake = context.getSystemService(PowerManager::class.java)
        .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tether:notification-hold")
        .apply { setReferenceCounted(false) }
    private val held = mutableMapOf<String, Held>()

    operator fun contains(key: String) = key in held

    fun hold(posted: StatusBarNotification) {
        held[posted.key]?.let {
            it.latest = posted
            return
        }
        val entry = Held(posted)
        held[posted.key] = entry
        awake.acquire(HOLD_MS + WAKE_MARGIN_MS)
        handler.postDelayed({ settle(posted.key) }, entry, HOLD_MS)
    }

    fun drop(key: String) {
        held.remove(key)?.let(handler::removeCallbacksAndMessages)
        sleepWhenEmpty()
    }

    fun clear() = held.keys.toList().forEach(::drop)

    private fun settle(key: String) {
        held.remove(key)?.let { settled(it.latest) }
        sleepWhenEmpty()
    }

    private fun sleepWhenEmpty() {
        if (held.isEmpty() && awake.isHeld) awake.release()
    }

    private class Held(var latest: StatusBarNotification)

    private companion object {
        const val HOLD_MS = 5_000L
        const val WAKE_MARGIN_MS = 1_000L
    }
}
