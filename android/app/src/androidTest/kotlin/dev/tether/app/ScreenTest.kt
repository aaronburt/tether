package dev.tether.app

import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ScreenTest {
    @Test
    fun appsScreenIsClearOfTheSystemBarsAndOpens() {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        val service = "dev.tether.app/dev.tether.app.NotificationForwarder"
        device.executeShellCommand("cmd notification allow_listener $service")
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val row = device.wait(Until.findObject(By.text("Apps to mirror")), 10_000)
            assertNotNull(row)
            var statusBar = 0
            scenario.onActivity { activity ->
                assertNull(activity.actionBar)
                statusBar = activity.window.decorView.rootWindowInsets
                    .getInsets(android.view.WindowInsets.Type.statusBars()).top
            }
            assertTrue(row.visibleBounds.top >= statusBar)
            row.click()
            assertNotNull(device.wait(Until.findObject(By.text("All apps")), 10_000))
        }
    }
}
