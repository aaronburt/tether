package dev.tether.app

import android.app.Notification
import android.os.ParcelFileDescriptor
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class SensitiveNotificationTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")

    @Test
    fun hiddenCodesReachTheListenerOnlyWhileAccessIsAllowed() {
        val allApps = app.choices.allApps
        app.choices.allApps = true
        shell("cmd notification allow_listener $LISTENER")
        try {
            setAccess(false)
            assertFalse(mirrored("hidden", "482913").contains("482913"))
            setAccess(true)
            assertTrue(mirrored("shown", "573024").contains("573024"))
            setAccess(false)
            assertFalse(mirrored("again", "916358").contains("916358"))
        } finally {
            setAccess(false)
            app.choices.allApps = allApps
        }
    }

    @Test
    fun switchStaysOffAndSaysWhyWithoutShizuku() {
        shell("cmd notification allow_listener $LISTENER")
        ActivityScenario.launch(MainActivity::class.java).use {
            scrollTo(By.text("Dangerous")).click()
            val switch = find(By.text("Show sensitive notifications"))
            picture("dangerous")
            switch.click()
            find(By.text("Show sensitive notifications?"))
            picture("sensitive-warning")
            find(By.text("Show them")).click()
            find(By.textStartsWith("Shizuku is not running"))
            picture("sensitive-without-shizuku")
            assertFalse(SensitiveAccess.allowed(app))
            device.pressBack()
            find(By.textContains("Apps to mirror"))
            find(By.text("Dangerous"))
            picture("dangerous-row")
        }
    }

    private fun setAccess(allowed: Boolean) {
        shell(SensitiveAccess.command(allowed).joinToString(" "))
        waitFor("access $allowed") { SensitiveAccess.allowed(app) == allowed }
        waitFor("listener") { app.links.notificationForwarder != null }
        val previous = app.links.notificationForwarder
        instrumentation.runOnMainSync { previous?.reconnect() }
        waitFor("new listener") {
            app.links.notificationForwarder.let { it != null && it !== previous }
        }
    }

    private fun mirrored(tag: String, code: String): String {
        val title = "tether-sensitive-$tag"
        shell("cmd notification post -t $title $tag 'Your verification code is $code'")
        var text: String? = null
        waitFor(title) {
            text = app.links.notificationForwarder?.activeNotifications
                ?.firstOrNull { it.tag == tag }
                ?.notification?.extras
                ?.getCharSequence(Notification.EXTRA_TEXT)?.toString()
            text != null
        }
        return text.orEmpty()
    }

    private fun shell(command: String) {
        val (output, input) = instrumentation.uiAutomation.executeShellCommandRw("sh")
        ParcelFileDescriptor.AutoCloseOutputStream(input).use {
            it.write("$command\nexit\n".toByteArray())
        }
        ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes() }
    }

    private fun waitFor(what: String, done: () -> Boolean) {
        val end = System.currentTimeMillis() + PATIENCE
        while (!done()) {
            assertTrue("timed out waiting for $what", System.currentTimeMillis() < end)
            Thread.sleep(200)
        }
    }

    private fun scrollTo(selector: BySelector): UiObject2 {
        val middle = device.displayWidth / 2
        val low = device.displayHeight * 7 / 10
        val high = device.displayHeight * 4 / 10
        repeat(SWIPES) {
            val found = device.wait(Until.findObject(selector), SETTLE)
            if (found != null && found.visibleBounds.bottom <= low) return settled(selector)
            device.swipe(middle, low, middle, high, SWIPE_STEPS)
            device.waitForIdle()
        }
        return find(selector)
    }

    private fun settled(selector: BySelector): UiObject2 {
        var bounds = find(selector).visibleBounds
        waitFor("$selector to stop moving") {
            val previous = bounds
            Thread.sleep(SETTLE)
            bounds = find(selector).visibleBounds
            bounds == previous
        }
        return find(selector)
    }

    private fun find(selector: BySelector): UiObject2 {
        val found = device.wait(Until.findObject(selector), PATIENCE)
        if (found == null) picture("sensitive-failure")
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
        const val LISTENER = "dev.tether.app/dev.tether.app.NotificationForwarder"
        const val PATIENCE = 15_000L
        const val SETTLE = 500L
        const val SWIPES = 25
        const val SWIPE_STEPS = 100
    }
}
