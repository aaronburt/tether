package dev.tether.app

import android.app.Application

class TetherApp : Application() {
    val links by lazy { Links(this) }
    val choices by lazy { Choices(this) }
    val quietPhone by lazy { QuietPhone(this, choices) }

    override fun onCreate() {
        super.onCreate()
        registerActivityLifecycleCallbacks(OwnScreens)
        quietPhone.end()
    }
}
