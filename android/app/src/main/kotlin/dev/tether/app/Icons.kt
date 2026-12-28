package dev.tether.app

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import java.io.ByteArrayOutputStream

private const val LARGEST_ICON = 32 * 1024

fun bitmap(drawable: Drawable, size: Int): Bitmap {
    val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    drawable.setBounds(0, 0, size, size)
    drawable.draw(Canvas(bitmap))
    return bitmap
}

fun appIcon(context: Context, name: String): ByteArray? = runCatching {
    val drawable = context.packageManager.getApplicationIcon(name)
    sequenceOf(96, 64)
        .map { size ->
            ByteArrayOutputStream().also {
                bitmap(drawable, size).compress(Bitmap.CompressFormat.PNG, 100, it)
            }.toByteArray()
        }
        .firstOrNull { it.size <= LARGEST_ICON }
}.getOrNull()
