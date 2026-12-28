package dev.tether.app

import android.view.WindowInsets
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class ScreenTest {
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")

    @Test
    fun appsScreenIsClearOfTheSystemBarsAndOpens() {
        val service = "dev.tether.app/dev.tether.app.NotificationForwarder"
        device.executeShellCommand("cmd notification disallow_listener $service")
        ActivityScenario.launch(MainActivity::class.java).use {
            find(By.text("Allow notification access"))
            picture("access")
        }
        device.executeShellCommand("cmd notification allow_listener $service")
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val row = find(By.textContains("Apps to mirror"))
            var statusBar = 0
            scenario.onActivity { activity ->
                assertNull(activity.actionBar)
                statusBar = activity.window.decorView.rootWindowInsets
                    .getInsets(WindowInsets.Type.statusBars()).top
            }
            assertTrue(find(By.text("Tether")).visibleBounds.top >= statusBar)
            picture("home")
            row.click()
            find(By.textContains("All apps"))
            assertTrue(find(By.textContains("Apps to mirror")).visibleBounds.top >= statusBar)
            device.wait(Until.gone(By.text("Loading your apps")), PATIENCE)
            picture("apps")
        }
        device.executeShellCommand("cmd uimode night yes")
        try {
            ActivityScenario.launch(MainActivity::class.java).use {
                find(By.textContains("Apps to mirror"))
                picture("home-dark")
            }
        } finally {
            device.executeShellCommand("cmd uimode night no")
        }
    }

    private fun find(selector: BySelector): UiObject2 {
        val found = device.wait(Until.findObject(selector), PATIENCE)
        if (found == null) {
            picture("failure")
            output?.let { device.dumpWindowHierarchy(File(it, "failure.xml")) }
        }
        assertNotNull(selector.toString(), found)
        return found
    }

    private fun picture(name: String) {
        device.waitForIdle()
        output?.let {
            File(it).mkdirs()
            device.takeScreenshot(File(it, "$name.png"))
        }
    }

    private companion object {
        const val PATIENCE = 10_000L
    }
}
