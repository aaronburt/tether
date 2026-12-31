package dev.tether.app

import android.app.Notification
import android.app.PendingIntent
import android.app.Person
import android.content.Intent
import android.os.Build
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class AppCallTest {
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private val caller = Person.Builder().setName("Example Caller").build()
    private val press = PendingIntent.getActivity(
        app,
        0,
        Intent(app, MainActivity::class.java),
        PendingIntent.FLAG_IMMUTABLE,
    )

    private fun builder() = Notification.Builder(app, "call-test")
        .setSmallIcon(R.drawable.status)
        .setContentTitle("Example Title")
        .setCategory(Notification.CATEGORY_CALL)

    @Test
    @SdkSuppress(minSdkVersion = Build.VERSION_CODES.S)
    fun aRingingCallStyleNamesItsCaller() {
        val style = Notification.CallStyle.forIncomingCall(caller, press, press)
        assertEquals(AppCall("Example Caller"), incomingAppCall(builder().setStyle(style).build()))
    }

    @Test
    @SdkSuppress(minSdkVersion = Build.VERSION_CODES.S)
    fun anAnsweredCallIsNotRinging() {
        val style = Notification.CallStyle.forOngoingCall(caller, press)
        val answered = builder().setStyle(style).setFullScreenIntent(press, true).build()
        assertNull(incomingAppCall(answered))
    }

    @Test
    fun withoutACallStyleTheTitleNamesTheCaller() {
        val ringing = builder().setFullScreenIntent(press, true).build()
        assertEquals(AppCall("Example Title"), incomingAppCall(ringing))
    }

    @Test
    fun otherNotificationsAreNotRingingCalls() {
        assertNull(incomingAppCall(builder().build()))
        val alarm = builder().setCategory(Notification.CATEGORY_ALARM)
            .setFullScreenIntent(press, true)
        assertNull(incomingAppCall(alarm.build()))
    }

    @Test
    fun onlyAnAppThatMayMakeItsOwnCallsCounts() {
        val calling = InstrumentationRegistry.getInstrumentation().context.packageName
        assertTrue(makesOwnCalls(app, calling))
        assertFalse(makesOwnCalls(app, app.packageName))
    }
}
