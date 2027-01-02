package dev.tether.app

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build

fun hasLocalNetworkAccess(context: Context): Boolean =
    Build.VERSION.SDK_INT < 37 ||
        context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) ==
        PackageManager.PERMISSION_GRANTED

fun localNetworkPermissions(): Array<String> = if (Build.VERSION.SDK_INT < 37) {
    emptyArray()
} else {
    arrayOf(Manifest.permission.ACCESS_LOCAL_NETWORK, Manifest.permission.POST_NOTIFICATIONS)
}
