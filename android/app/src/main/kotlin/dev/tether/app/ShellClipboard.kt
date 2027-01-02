package dev.tether.app

import android.content.AttributionSource
import android.content.ClipboardManager
import android.content.Context
import android.content.ContextWrapper
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import androidx.annotation.RequiresApi

private const val SHELL = "com.android.shell"
private const val SAMSUNG_CLIPBOARD = "semclipboard"
private const val SETTLE = 200L

private class ShellContext(base: Context) : ContextWrapper(base) {
    override fun getPackageName() = SHELL

    override fun getOpPackageName() = SHELL

    override fun getApplicationContext(): Context = this

    @RequiresApi(Build.VERSION_CODES.S)
    override fun getAttributionSource(): AttributionSource =
        AttributionSource.Builder(Process.SHELL_UID).setPackageName(SHELL).build()

    override fun getSystemService(name: String): Any? = super.getSystemService(name)?.also {
        if (name == CLIPBOARD_SERVICE || name == SAMSUNG_CLIPBOARD) useThisContext(it)
    }

    private fun useThisContext(service: Any) {
        generateSequence<Class<*>>(service.javaClass) { it.superclass }
            .mapNotNull { type -> runCatching { type.getDeclaredField("mContext") }.getOrNull() }
            .firstOrNull()
            ?.run {
                isAccessible = true
                set(service, this@ShellContext)
            }
    }
}

class ShellClipboard(context: Context) {
    private val clipboard = ShellContext(context).getSystemService(ClipboardManager::class.java)
    private val handler = Handler(Looper.getMainLooper())

    @Volatile
    private var report: ((String) -> Unit)? = null
    private val look = Runnable { clipboard.textToShare()?.let { report?.invoke(it) } }
    private val changed = ClipboardManager.OnPrimaryClipChangedListener {
        handler.removeCallbacks(look)
        handler.postDelayed(look, SETTLE)
    }

    @Synchronized
    fun watch(report: (String) -> Unit) {
        if (this.report == null) clipboard.addPrimaryClipChangedListener(changed)
        this.report = report
    }
}
