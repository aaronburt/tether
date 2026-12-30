package dev.tether.app

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Path
import android.os.Build
import android.provider.Settings
import android.text.TextUtils
import android.util.DisplayMetrics
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import uniffi.tether_core.ScreenControl

fun hasScreenControlAccess(context: Context): Boolean {
    val enabled = Settings.Secure.getString(
        context.contentResolver,
        Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES,
    ) ?: return false
    val expected = ComponentName(context, ScreenControlService::class.java)
    val splitter = TextUtils.SimpleStringSplitter(':')
    splitter.setString(enabled)
    while (splitter.hasNext()) {
        val entry = splitter.next()
        val parsed = ComponentName.unflattenFromString(entry) ?: continue
        if (parsed == expected) return true
    }
    return false
}

class ScreenControlService : AccessibilityService() {
    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
        onAvailabilityChanged?.invoke()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) = Unit

    override fun onInterrupt() = Unit

    override fun onUnbind(intent: Intent?): Boolean {
        if (instance === this) instance = null
        onAvailabilityChanged?.invoke()
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        if (instance === this) instance = null
        onAvailabilityChanged?.invoke()
        super.onDestroy()
    }

    fun perform(control: ScreenControl): Boolean = when (control) {
        ScreenControl.Back -> performGlobalAction(GLOBAL_ACTION_BACK)
        ScreenControl.Home -> performGlobalAction(GLOBAL_ACTION_HOME)
        ScreenControl.Recents -> performGlobalAction(GLOBAL_ACTION_RECENTS)
        is ScreenControl.Tap -> {
            if (OwnScreens.visible) return false
            if (!control.x.isFinite() || !control.y.isFinite()) return false
            val (width, height) = displayBounds()
            val px = (control.x.coerceIn(0.0, 1.0) * (width - 1)).toFloat()
            val py = (control.y.coerceIn(0.0, 1.0) * (height - 1)).toFloat()
            val path = Path().apply { moveTo(px, py) }
            val stroke = GestureDescription.StrokeDescription(path, 0L, TAP_DURATION_MS)
            dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
        }

        is ScreenControl.Swipe -> {
            if (OwnScreens.visible) return false
            if (!control.x1.isFinite() || !control.y1.isFinite() ||
                !control.x2.isFinite() || !control.y2.isFinite()
            ) {
                return false
            }
            val (width, height) = displayBounds()
            val x1 = (control.x1.coerceIn(0.0, 1.0) * (width - 1)).toFloat()
            val y1 = (control.y1.coerceIn(0.0, 1.0) * (height - 1)).toFloat()
            val x2 = (control.x2.coerceIn(0.0, 1.0) * (width - 1)).toFloat()
            val y2 = (control.y2.coerceIn(0.0, 1.0) * (height - 1)).toFloat()
            val duration = control.durationMs.toLong().coerceIn(1L, MAX_SWIPE_MS)
            val path = Path().apply {
                moveTo(x1, y1)
                lineTo(x2, y2)
            }
            val stroke = GestureDescription.StrokeDescription(path, 0L, duration)
            dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), null, null)
        }

        is ScreenControl.Text, is ScreenControl.Key -> type(control)
    }

    private fun type(control: ScreenControl): Boolean {
        if (!typingSupported || OwnScreens.visible) return false
        return RemoteKeyboard.forFocusedField(inputMethod)?.perform(control) ?: false
    }

    private fun displayBounds(): Pair<Int, Int> {
        val wm = getSystemService(WindowManager::class.java)
        return if (Build.VERSION.SDK_INT >= 30) {
            val bounds = wm.maximumWindowMetrics.bounds
            bounds.width().coerceAtLeast(2) to bounds.height().coerceAtLeast(2)
        } else {
            val metrics = DisplayMetrics()
            @Suppress("DEPRECATION")
            wm.defaultDisplay.getRealMetrics(metrics)
            metrics.widthPixels.coerceAtLeast(2) to metrics.heightPixels.coerceAtLeast(2)
        }
    }

    companion object {
        private const val TAP_DURATION_MS = 50L
        private const val MAX_SWIPE_MS = 2000L

        @Volatile
        var instance: ScreenControlService? = null
            private set

        @Volatile
        var onAvailabilityChanged: (() -> Unit)? = null

        fun isActive(context: Context): Boolean = instance != null && hasScreenControlAccess(context)
    }
}
