package dev.tether.app

import android.app.AppOpsManager
import android.content.ComponentName
import android.content.Context
import android.content.ServiceConnection
import android.os.Build
import android.os.IBinder
import android.os.Process
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import rikka.shizuku.Shizuku

object SensitiveAccess {
    private const val APP = "dev.tether.app"
    private const val OP = "android:receive_sensitive_notifications"
    private const val SHELL_OP = "RECEIVE_SENSITIVE_NOTIFICATIONS"
    private const val PATIENCE = 15_000L

    val supported = Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM

    fun command(allowed: Boolean) =
        listOf("cmd", "appops", "set", APP, SHELL_OP, if (allowed) "allow" else "default")

    fun allowed(context: Context): Boolean = supported && runCatching {
        context.getSystemService(AppOpsManager::class.java)
            .unsafeCheckOpNoThrow(OP, Process.myUid(), context.packageName) ==
            AppOpsManager.MODE_ALLOWED
    }.getOrDefault(false)

    suspend fun set(context: Context, allowed: Boolean): Boolean {
        val service = shizukuService(context, SensitiveAccessService::class.java, "sensitive")
        val bound = CompletableDeferred<IBinder>()
        val connection = object : ServiceConnection {
            override fun onServiceConnected(name: ComponentName?, binder: IBinder?) {
                if (binder != null) bound.complete(binder)
            }

            override fun onServiceDisconnected(name: ComponentName?) = Unit
        }
        return try {
            Shizuku.bindUserService(service, connection)
            val binder = withTimeoutOrNull(PATIENCE) { bound.await() } ?: return false
            withContext(Dispatchers.IO) {
                ISensitiveAccess.Stub.asInterface(binder).setAllowed(allowed)
            }
        } catch (_: Exception) {
            false
        } finally {
            runCatching { Shizuku.unbindUserService(service, connection, true) }
        }
    }
}
