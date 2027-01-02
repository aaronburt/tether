package dev.tether.app

import android.content.ComponentName
import android.content.Context
import android.content.ServiceConnection
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import kotlinx.coroutines.flow.MutableStateFlow
import rikka.shizuku.Shizuku

class ClipboardSource(
    context: Context,
    private val copied: (String) -> Unit,
    private val changed: () -> Unit,
) {
    val running = MutableStateFlow(false)
    private val service by lazy {
        shizukuService(context, ClipboardAccessService::class.java, "clipboard")
    }
    private val handler = Handler(Looper.getMainLooper())
    private val retry = Runnable { connect() }
    private val started = Shizuku.OnBinderReceivedListener { connect() }
    private val stopped = Shizuku.OnBinderDeadListener { report(false) }
    private var wanted = false

    private val listener = object : IClipboardListener.Stub() {
        override fun copied(text: String) {
            if (running.value) this@ClipboardSource.copied(text)
        }
    }

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, binder: IBinder?) {
            if (binder != null) serve(IClipboardAccess.Stub.asInterface(binder))
        }

        override fun onServiceDisconnected(name: ComponentName?) {
            report(false)
            handler.postDelayed(retry, RETRY_AFTER)
        }
    }

    fun allow(on: Boolean) {
        handler.post {
            when {
                on && wanted -> connect()
                on -> {
                    wanted = true
                    Shizuku.addBinderDeadListener(stopped)
                    Shizuku.addBinderReceivedListenerSticky(started)
                }
                wanted -> {
                    wanted = false
                    handler.removeCallbacks(retry)
                    Shizuku.removeBinderReceivedListener(started)
                    Shizuku.removeBinderDeadListener(stopped)
                    runCatching { Shizuku.unbindUserService(service, connection, true) }
                    report(false)
                }
            }
        }
    }

    internal fun serve(access: IClipboardAccess) {
        report(wanted && runCatching { access.watch(listener) }.isSuccess)
    }

    private fun connect() {
        handler.removeCallbacks(retry)
        if (wanted && !running.value && shizukuState() == ShizukuState.Ready) {
            runCatching { Shizuku.bindUserService(service, connection) }
            handler.postDelayed(retry, RETRY_AFTER)
        }
    }

    private fun report(on: Boolean) {
        if (running.value == on) return
        running.value = on
        changed()
    }

    private companion object {
        const val RETRY_AFTER = 10_000L
    }
}
