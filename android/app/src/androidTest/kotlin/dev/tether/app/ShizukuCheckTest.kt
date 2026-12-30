package dev.tether.app

import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class ShizukuCheckTest {
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")

    @Test
    fun switchTurnsAccessOnAndOffThroughShizuku() {
        device.executeShellCommand(
            "cmd notification allow_listener dev.tether.app/dev.tether.app.NotificationForwarder",
        )
        ActivityScenario.launch(MainActivity::class.java).use {
            waitFor("shizuku") { SensitiveAccess.shizuku() != ShizukuState.Missing }
            row().click()
            find(By.text("Show them")).click()
            find(By.textStartsWith("Allow all the time")).also { picture("shizuku-prompt") }.click()
            waitFor("allowed") { SensitiveAccess.allowed(app) }
            find(By.textStartsWith("On. Sign-in codes"))
            picture("shizuku-on")
            row().click()
            waitFor("removed") { !SensitiveAccess.allowed(app) }
            picture("shizuku-off")
        }
    }

    private fun row(): UiObject2 {
        val middle = device.displayWidth / 2
        val low = device.displayHeight * 7 / 10
        repeat(8) {
            val found = device.wait(Until.findObject(By.text("Show sensitive notifications")), 500)
            if (found != null && found.visibleBounds.bottom <= low) {
                Thread.sleep(2000)
                return find(By.text("Show sensitive notifications"))
            }
            device.swipe(middle, low, middle, device.displayHeight * 4 / 10, 100)
            device.waitForIdle()
        }
        return find(By.text("Show sensitive notifications"))
    }

    private fun find(selector: BySelector): UiObject2 {
        val found = device.wait(Until.findObject(selector), 20_000)
        if (found == null) picture("shizuku-failure")
        assertNotNull(selector.toString(), found)
        return found
    }

    private fun waitFor(what: String, done: () -> Boolean) {
        val end = System.currentTimeMillis() + 30_000
        while (!done()) {
            if (System.currentTimeMillis() >= end) picture("shizuku-failure")
            assertTrue("timed out waiting for $what", System.currentTimeMillis() < end)
            Thread.sleep(200)
        }
    }

    private fun picture(name: String) {
        device.waitForIdle()
        output?.let {
            File(it).mkdirs()
            device.takeScreenshot(File(it, "$name.png"))
        }
    }
}
