package dev.tether.app

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.os.ParcelFileDescriptor
import android.os.PersistableBundle
import android.os.SystemClock
import android.util.Log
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
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val device = UiDevice.getInstance(instrumentation)
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val clipboard = app.getSystemService(ClipboardManager::class.java)
    private val output = InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")

    @Test
    fun theClipboardIsSharedThroughShizuku() {
        ActivityScenario.launch(MainActivity::class.java).use {
            waitFor("shizuku") { shizukuState() != ShizukuState.Missing }
            device.scrollTo(By.text("Dangerous")).click()
            find(By.text("Share clipboard")).click()
            find(By.text("Share it")).click()
            find(By.textStartsWith("Allow all the time")).also { picture("shizuku-prompt") }.click()
            waitFor("sharing") { app.links.clipboard.running.value }
            find(By.text("On. Text you copy goes to your PCs"))
            picture("clipboard-on")
            waitFor("both desktops") {
                app.links.statuses.value.values.count { it == Status.Connected } == 2
            }
        }
        device.pressHome()
        SystemClock.sleep(3_000)
        copy("tether-shizuku-first")
        picture("clipboard-read-by-shell")
        copyFromPc(app, "tether-shizuku-from-pc")
        SystemClock.sleep(1_500)
        clipboard.setPrimaryClip(
            ClipData.newPlainText("test", "tether-shizuku-password").apply {
                description.extras = PersistableBundle().apply {
                    putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true)
                }
            },
        )
        SystemClock.sleep(1_500)

        Log.i("ShizukuCheck", shell("ps -A -o PID,USER,NAME | grep -i 'shizuku\\|tether'"))
        shell("pkill -f shizuku_server")
        waitFor("sharing to stop") { !app.links.clipboard.running.value }
        copy("tether-shizuku-while-stopped")
        val starter = app.packageManager.getApplicationInfo("moe.shizuku.privileged.api", 0)
            .nativeLibraryDir + "/libshizuku.so"
        Log.i("ShizukuCheck", shell(starter))
        waitFor("sharing to start again") { app.links.clipboard.running.value }
        SystemClock.sleep(2_000)
        copy("tether-shizuku-again")
        device.sleep()
        SystemClock.sleep(3_000)
        copy("tether-shizuku-screen-off")
        device.wakeUp()

        app.choices.shareClipboard = false
        LinkService.refresh(app)
        waitFor("sharing to end") { !app.links.clipboard.running.value }
        SystemClock.sleep(2_000)
        val left = shell("ps -A -o PID,USER,NAME | grep -i 'tether'")
        Log.i("ShizukuCheck", left)
        copy("tether-shizuku-after-off")
        assertTrue(left, !left.contains("clipboard"))
    }

    private fun copy(text: String) {
        clipboard.setPrimaryClip(ClipData.newPlainText("test", text))
        SystemClock.sleep(1_500)
    }

    private fun shell(command: String): String {
        val (output, input) = instrumentation.uiAutomation.executeShellCommandRw("sh")
        ParcelFileDescriptor.AutoCloseOutputStream(input).use {
            it.write("$command 2>&1\nexit\n".toByteArray())
        }
        return ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes().decodeToString() }
    }

    private fun find(selector: BySelector): UiObject2 {
        val found = device.wait(Until.findObject(selector), 20_000)
        if (found == null) picture("shizuku-failure")
        assertNotNull(selector.toString(), found)
        return found
    }

    private fun waitFor(what: String, done: () -> Boolean) {
        val end = System.currentTimeMillis() + 40_000
        while (!done()) {
            if (System.currentTimeMillis() >= end) picture("shizuku-failure")
            assertTrue("timed out waiting for $what", System.currentTimeMillis() < end)
            Thread.sleep(200)
        }
    }

    private fun picture(name: String) {
        output?.let {
            File(it).mkdirs()
            device.takeScreenshot(File(it, "$name.png"))
        }
    }
}
