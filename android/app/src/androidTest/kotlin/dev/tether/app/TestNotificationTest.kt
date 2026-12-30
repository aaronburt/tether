package dev.tether.app

import android.Manifest
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Direction
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.Notification
import uniffi.tether_core.ReplyResult
import java.io.File

@RunWith(AndroidJUnit4::class)
class TestNotificationTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TetherApp
    private val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")
    private val allApps = app.choices.allApps
    private val chosen = app.choices.chosen

    @Before
    fun mirrorNoApps() {
        app.choices.allApps = false
        app.choices.chosen = emptySet()
        shell("cmd notification allow_listener ${app.packageName}/${NotificationForwarder::class.java.name}")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            shell("pm grant ${app.packageName} ${Manifest.permission.POST_NOTIFICATIONS}")
        }
        await("the notification listener") { app.links.notificationForwarder != null }
        clearTestNotifications(app)
        await("an empty start") { mirrored().isEmpty() }
    }

    @After
    fun restore() {
        clearTestNotifications(app)
        app.choices.allApps = allApps
        app.choices.chosen = chosen
    }

    @Test
    fun testNotificationsAreMirroredAsTheirSummariesSay() {
        assertTrue(showSharedText(app, "a PC", "stays on the phone"))

        send(TestNotification.Message)
        await("the message") { texts() == listOf("Are you free later?") }
        val message = mirrored().single()
        assertEquals("Alex", message.title)
        var result: ReplyResult? = null
        instrumentation.runOnMainSync {
            result = app.links.notificationForwarder?.reply(message.key, message.time, "after six")
        }
        assertEquals(ReplyResult.SENT, result)
        await("the answer") { texts() == listOf("You replied: after six") }
        clear()

        send(TestNotification.NoTitle)
        await("the text without a title") { mirrored().singleOrNull()?.title == "" }
        clear()

        send(TestNotification.SignInCode)
        await("the sign-in code, hidden or not") { mirrored().size == 1 }
        clear()

        send(TestNotification.Burst)
        await("all ten") { texts().toSet().size == 10 }
        clear()

        send(TestNotification.Changing)
        await("the first text") { texts() == listOf("Before the change") }
        await("the changed text") { texts() == listOf("After the change") }
        clear()

        send(TestNotification.TakenBack)
        await("the notification") { mirrored().size == 1 }
        await("its removal") { mirrored().isEmpty() }
    }

    @Test
    fun unfinishedAndBriefTestNotificationsStayOnThePhone() {
        send(TestNotification.Download)
        send(TestNotification.Brief)
        val seen = mutableSetOf<String>()
        await("the finished download") {
            seen += mirrored().map { it.title }
            "Download finished" in seen
        }
        send(TestNotification.Silent)
        await("the silent notification") {
            seen += mirrored().map { it.title }
            "Silent" in seen
        }
        assertEquals(setOf("Download finished", "Silent"), seen)
    }

    @Test
    fun theDebugMenuSendsTheChosenNotification() {
        val device = UiDevice.getInstance(instrumentation)
        ActivityScenario.launch(MainActivity::class.java).use {
            val list = device.wait(Until.findObject(By.scrollable(true)), PATIENCE)
            assertNotNull("the settings list", list)
            list.setGestureMarginPercentage(0.2f)
            val row = list.scrollUntil(Direction.DOWN, Until.findObject(By.text("Debug")))
            assertNotNull("Debug", row)
            device.waitForIdle()
            picture(device, "debug-row")
            device.findObject(By.text("Debug")).click()
            val message = device.wait(Until.findObject(By.text("Message")), PATIENCE)
            assertNotNull("Message", message)
            picture(device, "debug")
            message.click()
            assertNotNull("Sent", device.wait(Until.findObject(By.text("Sent")), PATIENCE))
            await("the message") { texts() == listOf("Are you free later?") }
            device.findObject(By.text("Clear test notifications")).click()
            await("the message to be cleared") { mirrored().isEmpty() }
            device.pressBack()
            assertNotNull(
                "the main screen",
                device.wait(Until.findObject(By.textContains("Apps to mirror")), PATIENCE),
            )
        }
    }

    private fun send(kind: TestNotification) = assertTrue(sendTestNotification(app, kind))

    private fun clear() {
        clearTestNotifications(app)
        await("the test notifications to be cleared") { mirrored().isEmpty() }
    }

    private fun texts() = mirrored().map { it.text }

    private fun mirrored(): List<Notification> {
        var active: List<Notification>? = null
        instrumentation.runOnMainSync {
            active = app.links.notificationForwarder?.activeForMirroring()
        }
        return active.orEmpty()
    }

    private fun picture(device: UiDevice, name: String) {
        output?.let {
            File(it).mkdirs()
            device.takeScreenshot(File(it, "$name.png"))
        }
    }

    private fun shell(command: String) {
        val result = instrumentation.uiAutomation.executeShellCommand(command)
        ParcelFileDescriptor.AutoCloseInputStream(result).use { it.readBytes() }
    }

    private fun await(what: String, ready: () -> Boolean) {
        val deadline = SystemClock.elapsedRealtime() + PATIENCE
        while (!ready()) {
            assertTrue("timed out waiting for $what", SystemClock.elapsedRealtime() < deadline)
            SystemClock.sleep(100)
        }
    }

    private companion object {
        const val PATIENCE = 15_000L
    }
}
