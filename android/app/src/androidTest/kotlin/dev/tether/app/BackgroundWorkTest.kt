package dev.tether.app

import android.app.Notification
import android.os.Build
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class BackgroundWorkTest {
    private fun builder() = Notification.Builder(ApplicationProvider.getApplicationContext(), "work-test")
        .setSmallIcon(R.drawable.status)
        .setContentTitle("Auto back up")

    @Test
    fun unfinishedAndOngoingWorkIsRecognised() {
        assertTrue(isBackgroundWork(builder().setOngoing(true).build(), silent = false))
        assertTrue(isBackgroundWork(builder().setProgress(100, 40, false).build(), silent = false))
        assertTrue(isBackgroundWork(builder().setProgress(0, 0, true).build(), silent = false))
    }

    @Test
    fun workCategoriesCountOnlyWhileSilent() {
        for (category in listOf(Notification.CATEGORY_PROGRESS, Notification.CATEGORY_SERVICE)) {
            val notification = builder().setCategory(category).build()
            assertTrue(isBackgroundWork(notification, silent = true))
            assertFalse(isBackgroundWork(notification, silent = false))
        }
    }

    @Test
    fun finishedWorkAndOtherNotificationsAreNotWork() {
        assertFalse(isBackgroundWork(builder().setProgress(100, 100, false).build(), silent = true))
        assertFalse(isBackgroundWork(builder().setProgress(0, 0, false).build(), silent = true))
        val message = builder().setCategory(Notification.CATEGORY_MESSAGE).build()
        assertFalse(isBackgroundWork(message, silent = true))
    }

    @Test
    fun aJourneyWithProgressIsNotWork() {
        assumeTrue(Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA)
        val style = Notification.ProgressStyle()
            .addProgressSegment(Notification.ProgressStyle.Segment(100))
            .setProgress(40)
        assertFalse(isBackgroundWork(builder().setStyle(style).build(), silent = false))
    }
}
