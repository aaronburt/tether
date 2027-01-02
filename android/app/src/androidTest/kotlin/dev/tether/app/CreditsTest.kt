package dev.tether.app

import android.os.ParcelFileDescriptor
import android.os.SystemClock
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class CreditsTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")

    @Test
    fun everyCreditHasItsLicenceAndALink() {
        val credits = loadCredits(app).flatMap { it.credits }
        val names = credits.map { it.name }
        assertTrue(names.containsAll(listOf("Snow", "OkHttp")))
        assertFalse("rustls" in names)
        for (credit in credits) {
            assertTrue(credit.name, licenceText(app, credit).length > 500)
            assertTrue(credit.name, credit.link.startsWith("https://"))
        }
    }

    @Test
    fun licencesFlowInsteadOfKeepingTheirLineBreaks() {
        assertEquals(
            "1. Terms\n\nYou may copy this.",
            flowing("1. Terms\n--------\n\n  You may\n  copy this.\n"),
        )
    }

    @Test
    fun theCreditsMenuShowsWhoseCodeIsUsedAndItsLicence() {
        shell("cmd notification allow_listener $LISTENER")
        ActivityScenario.launch(MainActivity::class.java).use {
            device.scrollTo(By.text("Credits")).click()
            find(By.textStartsWith("Tether uses code from these projects"))
            picture("credits")
            device.scrollTo(By.text("Snow")).click()
            find(By.text("Open project page"))
            find(By.text("Licence: MIT"))
            find(By.textContains("Jake McGinty"))
            picture("credits-licence")
            device.pressBack()
            find(By.text("Snow"))
            device.pressBack()
            find(By.text("Credits"))
            find(By.textContains("Apps to mirror"))
            picture("credits-row")
        }
    }

    private fun shell(command: String) {
        val result = instrumentation.uiAutomation.executeShellCommand(command)
        ParcelFileDescriptor.AutoCloseInputStream(result).use { it.readBytes() }
    }

    private fun find(selector: BySelector): UiObject2 {
        val found = device.wait(Until.findObject(selector), PATIENCE)
        if (found == null) picture("credits-failure")
        assertNotNull(selector.toString(), found)
        return found
    }

    private fun picture(name: String) {
        device.waitForIdle()
        SystemClock.sleep(DRAWN)
        output?.let {
            File(it).mkdirs()
            device.takeScreenshot(File(it, "$name.png"))
        }
    }

    private companion object {
        const val LISTENER = "dev.tether.app/dev.tether.app.NotificationForwarder"
        const val PATIENCE = 15_000L
        const val DRAWN = 1_000L
    }
}
