package dev.tether.app

import android.os.ParcelFileDescriptor
import android.os.SystemClock
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.fail
import org.junit.Assume.assumeNotNull
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.generatePhoneKeys

@RunWith(AndroidJUnit4::class)
class EndToEndTest {
    @Test
    fun onlyChosenNotificationsReachTheDesktop() {
        val code = InstrumentationRegistry.getArguments().getString("pairingCode")
        assumeNotNull(code)
        val app = ApplicationProvider.getApplicationContext<TetherApp>()
        val keys = generatePhoneKeys()
        app.links.store.add(code!!, keys.privateKey, keys.publicKey)
        assertEquals(code, app.links.store.load().single().code)
        app.choices.allApps = false
        app.choices.chosen = setOf("com.android.shell")
        shell("cmd notification allow_listener ${app.packageName}/${app.packageName}.NotificationForwarder")

        ActivityScenario.launch(MainActivity::class.java).use {
            await("the desktop link") { Status.Connected in app.links.statuses.value.values }
            SystemClock.sleep(SETTLE)

            post(app, "tether-e2e-chosen")
            app.choices.chosen = emptySet()
            post(app, "tether-e2e-unchosen")
            app.choices.allApps = true
            post(app, "tether-e2e-all")
        }
    }

    private fun post(app: TetherApp, phrase: String) {
        shell("cmd notification post -t Tether $phrase $phrase")
        SystemClock.sleep(SETTLE)
        await("an acknowledgement") { app.links.unacknowledged() == 0 }
    }

    private fun shell(command: String) {
        val output = InstrumentationRegistry.getInstrumentation().uiAutomation
            .executeShellCommand(command)
        ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes() }
    }

    private fun await(what: String, condition: () -> Boolean) {
        val deadline = SystemClock.elapsedRealtime() + PATIENCE
        while (!condition()) {
            if (SystemClock.elapsedRealtime() > deadline) fail("timed out waiting for $what")
            SystemClock.sleep(200)
        }
    }

    private companion object {
        const val SETTLE = 4_000L
        const val PATIENCE = 30_000L
    }
}
