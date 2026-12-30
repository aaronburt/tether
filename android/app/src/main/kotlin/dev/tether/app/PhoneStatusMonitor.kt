package dev.tether.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.database.ContentObserver
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import uniffi.tether_core.PhoneNetwork
import uniffi.tether_core.PhoneStatus
import uniffi.tether_core.PowerState
import kotlin.math.roundToInt

internal fun phoneNetwork(capabilities: NetworkCapabilities): PhoneNetwork = when {
    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> PhoneNetwork.WIFI
    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> PhoneNetwork.MOBILE
    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> PhoneNetwork.ETHERNET
    capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN) -> PhoneNetwork.VPN
    else -> PhoneNetwork.OTHER
}

internal fun batteryLevel(intent: Intent?): UByte? {
    val level = intent?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: return null
    val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
    if (scale <= 0 || level !in 0..scale) return null
    return (100.0 * level / scale).roundToInt().toUByte()
}

internal fun powerState(intent: Intent?): PowerState =
    when (intent?.getIntExtra(BatteryManager.EXTRA_STATUS, BatteryManager.BATTERY_STATUS_UNKNOWN)) {
        BatteryManager.BATTERY_STATUS_CHARGING -> PowerState.CHARGING
        BatteryManager.BATTERY_STATUS_FULL -> PowerState.FULL
        BatteryManager.BATTERY_STATUS_DISCHARGING -> PowerState.ON_BATTERY
        BatteryManager.BATTERY_STATUS_NOT_CHARGING -> PowerState.NOT_CHARGING
        else -> PowerState.UNKNOWN
    }

internal class PhoneStatusMonitor(
    private val context: Context,
    private val changed: (PhoneStatus) -> Unit,
) {
    private val resolver = context.contentResolver
    private var network = PhoneNetwork.UNKNOWN

    @Volatile
    var current: PhoneStatus? = null
        private set

    private val batteryReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val status = current ?: return
            publish(status.copy(battery = batteryLevel(intent), power = powerState(intent)))
        }
    }

    private val nameObserver = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) {
            current?.let { publish(it.copy(name = deviceName())) }
        }
    }

    fun start() {
        if (current != null) return
        val filter = IntentFilter(Intent.ACTION_BATTERY_CHANGED)
        val battery = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.registerReceiver(batteryReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            context.registerReceiver(batteryReceiver, filter)
        }
        runCatching {
            val uri = Settings.Global.getUriFor(Settings.Global.DEVICE_NAME)
            resolver.registerContentObserver(uri, false, nameObserver)
        }
        publish(PhoneStatus(deviceName(), batteryLevel(battery), powerState(battery), network))
    }

    fun stop() {
        if (current == null) return
        current = null
        context.unregisterReceiver(batteryReceiver)
        resolver.unregisterContentObserver(nameObserver)
    }

    fun networkChanged(type: PhoneNetwork) {
        if (type == network) return
        network = type
        current?.let { publish(it.copy(network = network)) }
    }

    private fun deviceName(): String =
        runCatching { Settings.Global.getString(resolver, Settings.Global.DEVICE_NAME) }
            .getOrNull()?.trim().orEmpty().ifBlank { Build.MODEL }

    private fun publish(status: PhoneStatus) {
        if (current == status) return
        current = status
        changed(status)
    }
}
