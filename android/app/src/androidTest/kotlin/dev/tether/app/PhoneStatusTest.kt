package dev.tether.app

import android.content.Intent
import android.os.BatteryManager
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.PhoneNetwork
import uniffi.tether_core.PowerState

@RunWith(AndroidJUnit4::class)
class PhoneStatusTest {
    @Test
    fun monitorSendsTheCurrentNetworkOnStartAndOnlyChangesUntilStop() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val networks = mutableListOf<PhoneNetwork>()
        val monitor = PhoneStatusMonitor(instrumentation.targetContext) { networks.add(it.network) }
        instrumentation.runOnMainSync {
            monitor.networkChanged(PhoneNetwork.WIFI)
            monitor.start()
            monitor.start()
            monitor.networkChanged(PhoneNetwork.WIFI)
            monitor.networkChanged(PhoneNetwork.MOBILE)
            monitor.networkChanged(PhoneNetwork.UNKNOWN)
            monitor.stop()
            monitor.networkChanged(PhoneNetwork.ETHERNET)
            monitor.start()
            monitor.stop()
        }
        assertNull(monitor.current)
        assertEquals(
            listOf(PhoneNetwork.WIFI, PhoneNetwork.MOBILE, PhoneNetwork.UNKNOWN, PhoneNetwork.ETHERNET),
            networks,
        )
    }

    @Test
    fun batteryReadingsUseTheScaleAndKeepUnknownSeparateFromEmpty() {
        val intent = Intent(Intent.ACTION_BATTERY_CHANGED)
        assertNull(batteryLevel(null))
        assertNull(batteryLevel(intent))
        intent.putExtra(BatteryManager.EXTRA_LEVEL, 1)
        intent.putExtra(BatteryManager.EXTRA_SCALE, 0)
        assertNull(batteryLevel(intent))
        intent.putExtra(BatteryManager.EXTRA_SCALE, 3)
        assertEquals(33, batteryLevel(intent)?.toInt())
        intent.putExtra(BatteryManager.EXTRA_LEVEL, 0)
        assertEquals(0, batteryLevel(intent)?.toInt())
        intent.putExtra(BatteryManager.EXTRA_LEVEL, 3)
        assertEquals(100, batteryLevel(intent)?.toInt())
        intent.putExtra(BatteryManager.EXTRA_LEVEL, 4)
        assertNull(batteryLevel(intent))
    }

    @Test
    fun chargingTracksTheBatteryStateEvenWhenPluggedIn() {
        val intent = Intent(Intent.ACTION_BATTERY_CHANGED)
        intent.putExtra(BatteryManager.EXTRA_PLUGGED, BatteryManager.BATTERY_PLUGGED_AC)
        assertEquals(PowerState.UNKNOWN, powerState(intent))
        for ((status, power) in listOf(
            BatteryManager.BATTERY_STATUS_CHARGING to PowerState.CHARGING,
            BatteryManager.BATTERY_STATUS_FULL to PowerState.FULL,
            BatteryManager.BATTERY_STATUS_DISCHARGING to PowerState.ON_BATTERY,
            BatteryManager.BATTERY_STATUS_NOT_CHARGING to PowerState.NOT_CHARGING,
        )) {
            intent.putExtra(BatteryManager.EXTRA_STATUS, status)
            assertEquals(power, powerState(intent))
        }
    }
}
