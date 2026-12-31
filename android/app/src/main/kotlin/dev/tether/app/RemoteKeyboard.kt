package dev.tether.app

import android.accessibilityservice.InputMethod
import android.os.Build
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import uniffi.tether_core.ScreenControl
import uniffi.tether_core.ScreenKey

@get:ChecksSdkIntAtLeast(api = Build.VERSION_CODES.TIRAMISU)
val typingSupported = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
class RemoteKeyboard private constructor(
    private val field: InputMethod.AccessibilityInputConnection,
    private val editor: EditorInfo?,
) {
    fun perform(control: ScreenControl): Boolean {
        when (control) {
            is ScreenControl.Text -> field.commitText(control.text, 1, null)
            is ScreenControl.Key -> press(control.key, control.count.toInt())
            else -> return false
        }
        return true
    }

    private fun press(key: ScreenKey, count: Int) {
        repeat(count) { press(key) }
        waitUntilKeysAreQueuedBeforeLaterText()
    }

    private fun waitUntilKeysAreQueuedBeforeLaterText() {
        field.getCursorCapsMode(0)
    }

    private fun press(key: ScreenKey) {
        when (key) {
            ScreenKey.ENTER -> enter()
            ScreenKey.SELECT_ALL -> field.performContextMenuAction(android.R.id.selectAll)
            ScreenKey.BACKSPACE -> send(KeyEvent.KEYCODE_DEL)
            ScreenKey.DELETE -> send(KeyEvent.KEYCODE_FORWARD_DEL)
            ScreenKey.TAB -> send(KeyEvent.KEYCODE_TAB)
            ScreenKey.LEFT -> send(KeyEvent.KEYCODE_DPAD_LEFT)
            ScreenKey.RIGHT -> send(KeyEvent.KEYCODE_DPAD_RIGHT)
            ScreenKey.UP -> send(KeyEvent.KEYCODE_DPAD_UP)
            ScreenKey.DOWN -> send(KeyEvent.KEYCODE_DPAD_DOWN)
            ScreenKey.HOME -> send(KeyEvent.KEYCODE_MOVE_HOME)
            ScreenKey.END -> send(KeyEvent.KEYCODE_MOVE_END)
        }
    }

    private fun enter() {
        val options = editor?.imeOptions ?: 0
        val action = options and EditorInfo.IME_MASK_ACTION
        val submits = options and EditorInfo.IME_FLAG_NO_ENTER_ACTION == 0 &&
            action != EditorInfo.IME_ACTION_NONE &&
            action != EditorInfo.IME_ACTION_UNSPECIFIED
        if (submits) field.performEditorAction(action) else send(KeyEvent.KEYCODE_ENTER)
    }

    private fun send(code: Int) {
        val now = SystemClock.uptimeMillis()
        for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
            field.sendKeyEvent(
                KeyEvent(
                    now,
                    now,
                    action,
                    code,
                    0,
                    0,
                    KeyCharacterMap.VIRTUAL_KEYBOARD,
                    0,
                    KeyEvent.FLAG_SOFT_KEYBOARD or KeyEvent.FLAG_KEEP_TOUCH_MODE,
                    InputDevice.SOURCE_KEYBOARD,
                ),
            )
        }
    }

    companion object {
        fun forFocusedField(method: InputMethod?): RemoteKeyboard? {
            if (method == null || !method.currentInputStarted) return null
            val field = method.currentInputConnection ?: return null
            return RemoteKeyboard(field, method.currentInputEditorInfo)
        }
    }
}
