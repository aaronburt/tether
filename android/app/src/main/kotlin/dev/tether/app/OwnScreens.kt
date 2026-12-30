package dev.tether.app

import android.app.Activity
import android.app.Application
import android.os.Build
import android.os.Bundle
import android.view.View

object OwnScreens : Application.ActivityLifecycleCallbacks {
    @Volatile
    private var started = 0

    val visible: Boolean
        get() = started > 0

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

    override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) = Unit

    override fun onActivityResumed(activity: Activity) = Unit

    override fun onActivityPaused(activity: Activity) = Unit

    override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) = Unit

    override fun onActivityDestroyed(activity: Activity) = Unit
}
