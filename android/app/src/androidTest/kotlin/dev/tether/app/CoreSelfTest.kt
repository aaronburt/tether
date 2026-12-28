package dev.tether.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.coreSelfTest

@RunWith(AndroidJUnit4::class)
class CoreSelfTest {
    @Test
    fun rustCoreEncryptsAndDecryptsOnDevice() {
        assertTrue(coreSelfTest().endsWith("OK"))
    }
}
