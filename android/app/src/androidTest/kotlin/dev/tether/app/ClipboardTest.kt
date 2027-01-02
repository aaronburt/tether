package dev.tether.app

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.net.Uri
import android.os.PersistableBundle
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
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.util.Collections

@RunWith(AndroidJUnit4::class)
class ClipboardTest {
    private val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val clipboard = app.getSystemService(ClipboardManager::class.java)
    private val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")

    @Test
    fun onlyTextThatMayLeaveThePhoneIsReadInTheBackground() {
        copy(ClipData.newPlainText("test", "copied before"))
        val seen = Collections.synchronizedList(mutableListOf<String>())
        CopiesSeenByShell(seen::add).use { shell ->
            shell.awaitStart()
            copy(ClipData.newPlainText("test", "the first text"))
            copy(
                ClipData.newPlainText("test", "a password").apply {
                    description.extras = PersistableBundle().apply {
                        putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true)
                    }
                },
            )
            copyFromPc(app, "sent by a PC")
            SystemClock.sleep(GAP)
            copy(ClipData.newRawUri("test", Uri.parse("content://dev.tether.example/picture")))
            copy(ClipData.newPlainText("test", "x".repeat(45 * 1024 + 1)))
            copy(ClipData.newHtmlText("test", "the last text", "<b>the last text</b>"))
            val deadline = SystemClock.elapsedRealtime() + PATIENCE
            while (seen.lastOrNull() != "the last text" && SystemClock.elapsedRealtime() < deadline) {
                SystemClock.sleep(100)
            }
        }
        assertEquals(listOf("the first text", "the last text"), seen)
    }

    @Test
    fun sharingTheClipboardStaysOffAndSaysWhyWithoutShizuku() {
        app.choices.shareClipboard = false
        device.executeShellCommand(
            "cmd notification allow_listener ${app.packageName}/${NotificationForwarder::class.java.name}",
        )
        ActivityScenario.launch(MainActivity::class.java).use {
            device.scrollTo(By.text("Receive clipboard"))
            picture("receive-clipboard")
            device.scrollTo(By.text("Dangerous")).click()
            find(By.text("Share clipboard")).click()
            find(By.text("Share clipboard?"))
            picture("clipboard-warning")
            find(By.text("Cancel")).click()
            assertFalse(app.choices.shareClipboard)
            find(By.text("Share clipboard")).click()
            find(By.text("Share it")).click()
            find(By.textStartsWith("Shizuku is not running"))
            picture("clipboard-without-shizuku")
            assertFalse(app.choices.shareClipboard)
        }
    }

    private fun copy(clip: ClipData) {
        clipboard.setPrimaryClip(clip)
        SystemClock.sleep(GAP)
    }

    private fun find(selector: BySelector): UiObject2 {
        val found = device.wait(Until.findObject(selector), PATIENCE)
        if (found == null) picture("clipboard-failure")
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
        const val GAP = 1_000L
        const val PATIENCE = 15_000L
    }
}
