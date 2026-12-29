package dev.tether.app

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.location.LocationRequest
import android.os.Build
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import uniffi.tether_core.LocationFix
import kotlin.math.roundToInt

fun hasLocationAccess(context: Context): Boolean {
    fun granted(permission: String) =
        context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED
    return (granted(Manifest.permission.ACCESS_FINE_LOCATION) ||
        granted(Manifest.permission.ACCESS_COARSE_LOCATION)) &&
        granted(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
}

class Locator(private val context: Context) {
    private val manager = context.getSystemService(LocationManager::class.java)
    private val handler = Handler(Looper.getMainLooper())

    @SuppressLint("MissingPermission")
    fun locate(reply: (LocationFix?) -> Unit) {
        val provider = provider()
        if (provider == null || !hasLocationAccess(context)) return reply(null)
        var answered = false
        val cancel = CancellationSignal()
        var listener: LocationListener? = null
        fun answer(found: Location?) {
            if (answered) return
            answered = true
            handler.removeCallbacksAndMessages(cancel)
            cancel.cancel()
            listener?.let(manager::removeUpdates)
            val best = found ?: runCatching { manager.getLastKnownLocation(provider) }.getOrNull()
            reply(best?.takeIf { hasLocationAccess(context) }?.let(::fix))
        }
        handler.postAtTime({ answer(null) }, cancel, android.os.SystemClock.uptimeMillis() + PATIENCE)
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val request = LocationRequest.Builder(0)
                    .setQuality(LocationRequest.QUALITY_HIGH_ACCURACY)
                    .setDurationMillis(PATIENCE)
                    .build()
                manager.getCurrentLocation(provider, request, cancel, context.mainExecutor, ::answer)
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                manager.getCurrentLocation(provider, cancel, context.mainExecutor, ::answer)
            } else {
                val once = LocationListener { answer(it) }
                listener = once
                manager.requestLocationUpdates(provider, 0, 0f, once, Looper.getMainLooper())
            }
        }.onFailure { answer(null) }
    }

    private fun provider(): String? {
        val wanted = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) add(LocationManager.FUSED_PROVIDER)
            add(LocationManager.GPS_PROVIDER)
            add(LocationManager.NETWORK_PROVIDER)
        }
        val enabled = manager.getProviders(true)
        return wanted.firstOrNull { it in enabled }
    }

    private fun fix(location: Location) = LocationFix(
        latitudeE7 = (location.latitude * 1e7).roundToInt(),
        longitudeE7 = (location.longitude * 1e7).roundToInt(),
        accuracy = location.accuracy.coerceAtLeast(0f).roundToInt().toUInt(),
        time = location.time,
    )

    private companion object {
        const val PATIENCE = 30_000L
    }
}
