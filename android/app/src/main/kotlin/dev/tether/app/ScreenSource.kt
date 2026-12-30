package dev.tether.app

import android.view.Surface

interface ScreenSource {
    val width: Int
    val height: Int
    val surface: Surface

    fun seen(frame: UInt) = Unit

    fun close()
}
