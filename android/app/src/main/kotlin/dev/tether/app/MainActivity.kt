package dev.tether.app

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.widget.TextView
import uniffi.tether_core.coreSelfTest

/** Throwaway screen proving that Kotlin can call the Rust core on a real phone. */
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Catches Throwable because a missing native library is an Error.
        val result = try {
            "PASS\n\n${coreSelfTest()}"
        } catch (e: Throwable) {
            "FAIL\n\n$e"
        }
        val device = "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}, ${Build.SUPPORTED_ABIS.first()}"
        setContentView(TextView(this).apply {
            text = "$result\n\n$device"
            textSize = 20f
            gravity = Gravity.CENTER
            setPadding(48, 48, 48, 48)
        })
    }
}
