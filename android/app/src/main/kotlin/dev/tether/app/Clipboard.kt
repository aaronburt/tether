package dev.tether.app

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.PersistableBundle

private const val SENSITIVE = "android.content.extra.IS_SENSITIVE"
private const val FROM_PC = "dev.tether.app.FROM_PC"
private const val LONGEST_COPIED = 45 * 1024

fun copyFromPc(context: Context, text: String) {
    val clip = ClipData.newPlainText("Tether", text)
    clip.description.extras = PersistableBundle().apply { putBoolean(FROM_PC, true) }
    runCatching { context.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip) }
}

fun mayLeave(description: ClipDescription): Boolean {
    val extras = description.extras ?: PersistableBundle.EMPTY
    return description.hasMimeType("text/*") &&
        !extras.getBoolean(SENSITIVE) &&
        !extras.getBoolean(FROM_PC)
}

fun ClipboardManager.textToShare(): String? {
    if (primaryClipDescription?.let(::mayLeave) != true) return null
    return primaryClip
        ?.takeIf { mayLeave(it.description) && it.itemCount > 0 }
        ?.getItemAt(0)?.text?.toString()
        ?.takeIf { it.isNotEmpty() && it.length <= LONGEST_COPIED }
}
