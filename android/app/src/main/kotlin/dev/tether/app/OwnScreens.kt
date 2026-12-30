package dev.tether.app

import android.app.Activity
import android.app.Application
import android.os.Build
import android.os.Bundle
import android.view.View
import android.view.WindowManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.window.SecureFlagPolicy

object OwnScreens : Application.ActivityLifecycleCallbacks {
    @Volatile
    private var started = 0

    val visible: Boolean
        get() = started > 0

    private val activities = mutableSetOf<Activity>()

    var hidden by mutableStateOf(false)
        private set

    val dialogPolicy: SecureFlagPolicy
        get() = if (hidden) SecureFlagPolicy.SecureOn else SecureFlagPolicy.Inherit

    fun hideFromCapture(hide: Boolean) {
        hidden = hide
        activities.forEach(::apply)
    }

    private fun apply(activity: Activity) {
        if (hidden) {
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
            activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
    }

    override fun onActivityStarted(activity: Activity) {
        started++
        if (Build.VERSION.SDK_INT >= 34) {
            activity.window.decorView.setAccessibilityDataSensitive(
                View.ACCESSIBILITY_DATA_SENSITIVE_YES,
            )
        }
    }

    override fun onActivityStopped(activity: Activity) {
        started--
    }

    override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {
        activities.add(activity)
        apply(activity)
    }

    override fun onActivityResumed(activity: Activity) = Unit

    override fun onActivityPaused(activity: Activity) = Unit

    override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) = Unit

    override fun onActivityDestroyed(activity: Activity) {
        activities.remove(activity)
    }
}
