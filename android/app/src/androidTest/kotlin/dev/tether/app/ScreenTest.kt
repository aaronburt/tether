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
    fun appsTabIsClearOfTheSystemBarsAndOpens() {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val tab = device.wait(Until.findObject(By.text("Apps")), 10_000)
            assertNotNull(tab)
            var statusBar = 0
            scenario.onActivity { activity ->
                assertNull(activity.actionBar)
                statusBar = activity.window.decorView.rootWindowInsets
                    .getInsets(android.view.WindowInsets.Type.statusBars()).top
            }
            assertTrue(tab.visibleBounds.top >= statusBar)
            tab.click()
            assertNotNull(device.wait(Until.findObject(By.text("All apps except Tether")), 10_000))
        }
    }
}
