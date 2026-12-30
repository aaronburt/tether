package dev.tether.app

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.app.UiAutomation
import android.graphics.Color
import android.graphics.Path
import android.graphics.Point
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.View
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Configurator
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.ScreenControl
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
class OwnScreensTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TetherApp

    @Test
    fun remoteControlCannotTouchTether() {
        Configurator.getInstance().uiAutomationFlags =
            UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES
        val device = UiDevice.getInstance(instrumentation)
        val ringBefore = app.choices.ringPhone
        app.choices.ringPhone = false
        shell("cmd notification allow_listener ${app.packageName}/${NotificationForwarder::class.java.name}")
        if (Build.VERSION.SDK_INT >= 33) {
            shell("pm grant ${app.packageName} android.permission.POST_NOTIFICATIONS")
        }
        shell(
            "settings put secure enabled_accessibility_services " +
                "${app.packageName}/${ScreenControlService::class.java.name}",
        )
        shell("settings put secure accessibility_enabled 1")
        try {
            await("screen control to connect") { ScreenControlService.instance != null }
            val service = checkNotNull(ScreenControlService.instance)
            ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                val list = device.wait(Until.findObject(By.scrollable(true)), PATIENCE)
                assertNotNull("the settings list", list)
                list.setGestureMarginPercentage(0.2f)
                val found = list.scrollUntil(
                    Direction.DOWN,
                    Until.findObject(By.text("Ring this phone")),
                )
                assertNotNull("Ring this phone", found)
                device.waitForIdle()
                val target = found.visibleCenter
                val tap = ScreenControl.Tap(
                    target.x.toDouble() / (device.displayWidth - 1),
                    target.y.toDouble() / (device.displayHeight - 1),
                )

                assertFalse(perform(service, tap))
                assertFalse(perform(service, ScreenControl.Swipe(0.5, 0.8, 0.5, 0.2, 200u)))
                SystemClock.sleep(SETTLE)
                assertFalse(app.choices.ringPhone)

                if (Build.VERSION.SDK_INT >= 34) {
                    touch(service, target)
                    SystemClock.sleep(SETTLE)
                    assertFalse(app.choices.ringPhone)

                    scenario.onActivity {
                        it.window.decorView.setAccessibilityDataSensitive(
                            View.ACCESSIBILITY_DATA_SENSITIVE_NO,
                        )
                    }
                    touch(service, target)
                    await("the same gesture to land without the window filter") {
                        app.choices.ringPhone
                    }
                }

                assertTrue(perform(service, ScreenControl.Home))
                await("Tether to leave the screen") { !OwnScreens.visible }
                assertTrue(perform(service, tap))
            }
        } finally {
            shell("settings delete secure enabled_accessibility_services")
            shell("settings put secure accessibility_enabled 0")
            app.choices.ringPhone = ringBefore
        }
    }

    @Test
    fun tetherIsBlankInCapturesWhileHidden() {
        shell("cmd notification allow_listener ${app.packageName}/${NotificationForwarder::class.java.name}")
        val device = UiDevice.getInstance(instrumentation)
        try {
            ActivityScenario.launch(MainActivity::class.java).use {
                assertNotNull(device.wait(Until.findObject(By.text("Tether")), PATIENCE))
                await("Tether to be capturable") { !captureIsBlank() }
                instrumentation.runOnMainSync { OwnScreens.hideFromCapture(true) }
                await("Tether to be blank in a capture") { captureIsBlank() }
                instrumentation.runOnMainSync { OwnScreens.hideFromCapture(false) }
                await("Tether to be capturable again") { !captureIsBlank() }
            }
            instrumentation.runOnMainSync { OwnScreens.hideFromCapture(true) }
            ActivityScenario.launch(MainActivity::class.java).use {
                assertNotNull(device.wait(Until.findObject(By.text("Tether")), PATIENCE))
                await("a newly opened screen to be blank") { captureIsBlank() }
            }
        } finally {
            instrumentation.runOnMainSync { OwnScreens.hideFromCapture(false) }
        }
    }

    private fun captureIsBlank(): Boolean {
        instrumentation.waitForIdleSync()
        val picture = instrumentation
            .getUiAutomation(UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES)
            .takeScreenshot() ?: return false
        val colors = (1..9).flatMap { column ->
            (2..8).map { row -> picture.getPixel(picture.width * column / 10, picture.height * row / 10) }
        }.toSet()
        picture.recycle()
        return colors == setOf(Color.BLACK)
    }

    private fun perform(service: ScreenControlService, control: ScreenControl): Boolean {
        var accepted = false
        instrumentation.runOnMainSync { accepted = service.perform(control) }
        return accepted
    }

    private fun touch(service: AccessibilityService, at: Point) {
        val done = CountDownLatch(1)
        val path = Path().apply { moveTo(at.x.toFloat(), at.y.toFloat()) }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0L, 50L))
            .build()
        val callback = object : AccessibilityService.GestureResultCallback() {
            override fun onCompleted(gestureDescription: GestureDescription?) = done.countDown()
        }
        instrumentation.runOnMainSync {
            assertTrue(service.dispatchGesture(gesture, callback, null))
        }
        assertTrue("gesture to complete", done.await(PATIENCE, TimeUnit.MILLISECONDS))
    }

    private fun await(what: String, ready: () -> Boolean) {
        val deadline = SystemClock.elapsedRealtime() + PATIENCE
        while (!ready() && SystemClock.elapsedRealtime() < deadline) SystemClock.sleep(100)
        assertTrue(what, ready())
    }

    private fun shell(command: String) {
        val output = instrumentation
            .getUiAutomation(UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES)
            .executeShellCommand(command)
        ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes() }
    }

    private companion object {
        const val PATIENCE = 10_000L
        const val SETTLE = 1_000L
    }
}
