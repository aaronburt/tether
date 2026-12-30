package dev.tether.app

import android.os.SystemClock
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue

private const val PATIENCE = 15_000L
private const val SETTLE = 500L
private const val SWIPES = 25
private const val SWIPE_STEPS = 100

fun UiDevice.scrollTo(selector: BySelector): UiObject2 {
    val middle = displayWidth / 2
    val low = displayHeight * 7 / 10
    val high = displayHeight * 4 / 10
    repeat(SWIPES) {
        val found = wait(Until.findObject(selector), SETTLE)
        if (found != null && found.visibleBounds.bottom <= low) return settled(selector)
        swipe(middle, low, middle, high, SWIPE_STEPS)
        waitForIdle()
    }
    return present(selector)
}

private fun UiDevice.settled(selector: BySelector): UiObject2 {
    val deadline = SystemClock.elapsedRealtime() + PATIENCE
    var previous = present(selector).visibleBounds
    while (true) {
        SystemClock.sleep(SETTLE)
        val found = present(selector)
        if (found.visibleBounds == previous) return found
        assertTrue("$selector to stop moving", SystemClock.elapsedRealtime() < deadline)
        previous = found.visibleBounds
    }
}

private fun UiDevice.present(selector: BySelector): UiObject2 {
    val found = wait(Until.findObject(selector), PATIENCE)
    assertNotNull(selector.toString(), found)
    return found
}
