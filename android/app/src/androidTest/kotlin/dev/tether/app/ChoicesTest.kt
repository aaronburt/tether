package dev.tether.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ChoicesTest {
    @Test
    fun systemUiIsExcludedWithAllAppsAndWithExplicitSelection() {
        val choices = Choices(InstrumentationRegistry.getInstrumentation().context)
        choices.chosen = setOf("com.android.systemui", "com.example.messages")
        for (all in listOf(false, true)) {
            choices.allApps = all
            assertFalse(choices.forwards("com.android.systemui"))
            assertTrue(choices.forwards("com.example.messages"))
        }
    }
}
