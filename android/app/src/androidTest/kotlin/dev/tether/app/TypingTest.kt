package dev.tether.app

import android.app.UiAutomation
import android.content.ComponentName
import android.content.Intent
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Configurator
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.ScreenControl
import uniffi.tether_core.ScreenKey

@RunWith(AndroidJUnit4::class)
class TypingTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app = instrumentation.targetContext.applicationContext as TetherApp
    private lateinit var device: UiDevice

    @Before
    fun connectScreenControl() {
        Configurator.getInstance().uiAutomationFlags =
            UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES
        device = UiDevice.getInstance(instrumentation)
        shell(
            "settings put secure enabled_accessibility_services " +
                "${app.packageName}/${ScreenControlService::class.java.name}",
        )
        shell("settings put secure accessibility_enabled 1")
        await("screen control to connect") { ScreenControlService.instance != null }
        assertTrue(typingSupported)
    }

    @After
    fun disconnectScreenControl() {
        device.pressHome()
        shell("settings delete secure enabled_accessibility_services")
        shell("settings put secure accessibility_enabled 0")
    }

    @Test
    fun typingFromThePcFillsInTheFocusedField() {
        openFields()

        focus("note")
        type("Helo 世界 👋🏽")
        awaitText("note", "Helo 世界 👋🏽")
        press(ScreenKey.SELECT_ALL)
        type("Helo")
        awaitText("note", "Helo")
        press(ScreenKey.LEFT)
        type("l")
        press(ScreenKey.HOME)
        press(ScreenKey.DELETE)
        type("J")
        press(ScreenKey.END)
        type("xyz")
        press(ScreenKey.BACKSPACE, 3)
        press(ScreenKey.ENTER)
        type("two\nthree")
        awaitText("note", "Jello\ntwo\nthree")

        focus("search")
        type("cats")
        press(ScreenKey.ENTER)
        awaitText("outcome", "searched cats")

        focus("password")
        type("hunter2")
        press(ScreenKey.ENTER)
        awaitText("outcome", "unlocked hunter2")
        assertEquals("Jello\ntwo\nthree", read("note"))
    }

    @Test
    fun typingFromThePcCannotReachTetherOrAnUnfocusedScreen() {
        openFields()
        focus("note")
        type("before")
        awaitText("note", "before")

        app.startActivity(
            Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
        )
        await("Tether to be on screen") { OwnScreens.visible }
        assertFalse(perform(ScreenControl.Text("no")))
        assertFalse(perform(ScreenControl.Key(ScreenKey.ENTER, 1u)))

        device.pressHome()
        await("Tether to leave the screen") { !OwnScreens.visible }
        await("the launcher to take no typing") { !perform(ScreenControl.Text("no")) }
    }

    private fun openFields() {
        val fields = ComponentName(
            instrumentation.context.packageName,
            "dev.tether.app.TypingField",
        )
        shell("am start -W -f 0x10008000 -n ${fields.flattenToString()}")
        await("the fields to show") { find("note") != null }
        await("Tether to be off the screen") { !OwnScreens.visible }
    }

    private fun focus(name: String) {
        checkNotNull(find(name)) { name }.click()
        await("$name to take the focus") { find(name)?.isFocused == true }
        SystemClock.sleep(SETTLE)
    }

    private fun find(name: String): UiObject2? =
        device.wait(Until.findObject(By.desc(name)), PATIENCE)

    private fun read(name: String): String? = find(name)?.text

    private fun awaitText(name: String, expected: String) {
        val deadline = SystemClock.elapsedRealtime() + PATIENCE
        while (read(name) != expected && SystemClock.elapsedRealtime() < deadline) {
            SystemClock.sleep(100)
        }
        assertEquals(name, expected, read(name))
    }

    private fun type(text: String) = assertTrue(text, perform(ScreenControl.Text(text)))

    private fun press(key: ScreenKey, count: Int = 1) =
        assertTrue("$key", perform(ScreenControl.Key(key, count.toUByte())))

    private fun perform(control: ScreenControl): Boolean {
        val service = checkNotNull(ScreenControlService.instance)
        var accepted = false
        instrumentation.runOnMainSync { accepted = service.perform(control) }
        return accepted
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
