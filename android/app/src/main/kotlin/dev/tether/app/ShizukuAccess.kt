package dev.tether.app

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import rikka.shizuku.Shizuku

enum class ShizukuState { Missing, Denied, CanAsk, Ready }

fun shizukuState(): ShizukuState = runCatching {
    when {
        !Shizuku.pingBinder() || Shizuku.isPreV11() -> ShizukuState.Missing
        Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED -> ShizukuState.Ready
        Shizuku.shouldShowRequestPermissionRationale() -> ShizukuState.Denied
        else -> ShizukuState.CanAsk
    }
}.getOrDefault(ShizukuState.Missing)

fun shizukuService(context: Context, service: Class<*>, name: String): Shizuku.UserServiceArgs =
    Shizuku.UserServiceArgs(ComponentName(context.packageName, service.name))
        .daemon(false)
        .processNameSuffix(name)
        .version(
            context.packageManager.getPackageInfo(context.packageName, 0).longVersionCode.toInt(),
        )

@Composable
fun rememberShizukuRequest(
    code: Int,
    granted: () -> Unit,
    refused: (String) -> Unit,
): () -> Unit {
    var waiting by rememberSaveable { mutableStateOf(false) }
    val onGranted by rememberUpdatedState(granted)
    val onRefused by rememberUpdatedState(refused)
    DisposableEffect(code) {
        val listener = Shizuku.OnRequestPermissionResultListener { answered, result ->
            if (answered == code && waiting) {
                waiting = false
                if (result == PackageManager.PERMISSION_GRANTED) {
                    onGranted()
                } else {
                    onRefused("Shizuku did not give Tether permission.")
                }
            }
        }
        Shizuku.addRequestPermissionResultListener(listener)
        onDispose { Shizuku.removeRequestPermissionResultListener(listener) }
    }
    return {
        when (shizukuState()) {
            ShizukuState.Ready -> onGranted()
            ShizukuState.CanAsk -> {
                waiting = true
                Shizuku.requestPermission(code)
            }
            ShizukuState.Denied ->
                onRefused("Shizuku is blocking Tether. Allow it in the Shizuku app.")
            ShizukuState.Missing ->
                onRefused("Shizuku is not running. Install it, start it, then try again.")
        }
    }
}
