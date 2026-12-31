package dev.tether.app

import android.Manifest
import android.app.Notification
import android.app.Person
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.telecom.TelecomManager

private const val CALL_STYLE = "android.app.Notification\$CallStyle"
private const val CALL_TYPE = "android.callType"
private const val CALL_PERSON = "android.callPerson"
private const val SHOWS_PHONE_CALLS = "android.permission.CONTROL_INCALL_EXPERIENCE"
private const val TYPE_UNKNOWN = 0
private const val TYPE_INCOMING = 1

data class AppCall(val caller: String)

fun incomingAppCall(notification: Notification): AppCall? {
    val extras = notification.extras
    val isCall = notification.category == Notification.CATEGORY_CALL ||
        extras.getString(Notification.EXTRA_TEMPLATE) == CALL_STYLE
    val rings = when (extras.getInt(CALL_TYPE, TYPE_UNKNOWN)) {
        TYPE_INCOMING -> true
        TYPE_UNKNOWN -> notification.fullScreenIntent != null
        else -> false
    }
    if (!isCall || !rings) return null
    val title = extras.getCharSequence(Notification.EXTRA_TITLE)
    val caller = callPerson(extras)?.name?.takeIf { it.isNotBlank() } ?: title
    return AppCall(caller?.toString()?.trim().orEmpty())
}

fun makesOwnCalls(context: Context, packageName: String): Boolean {
    val telecom = context.getSystemService(TelecomManager::class.java)
    if (packageName == telecom?.defaultDialerPackage) return false
    fun holds(permission: String) = context.packageManager
        .checkPermission(permission, packageName) == PackageManager.PERMISSION_GRANTED
    return holds(Manifest.permission.MANAGE_OWN_CALLS) && !holds(SHOWS_PHONE_CALLS)
}

@Suppress("DEPRECATION")
private fun callPerson(extras: Bundle): Person? =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        extras.getParcelable(CALL_PERSON, Person::class.java)
    } else {
        extras.getParcelable<Person>(CALL_PERSON)
    }
