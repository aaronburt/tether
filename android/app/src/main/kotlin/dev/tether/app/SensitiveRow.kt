package dev.tether.app

import android.content.pm.PackageManager
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.launch
import rikka.shizuku.Shizuku

private const val SHIZUKU_REQUEST = 1

@Composable
fun SensitiveRow(app: TetherApp, resumed: Int) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var allowed by remember { mutableStateOf(SensitiveAccess.allowed(context)) }
    var warning by rememberSaveable { mutableStateOf(false) }
    var wanted by rememberSaveable { mutableStateOf<Boolean?>(null) }
    var working by remember { mutableStateOf(false) }
    var problem by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(resumed) { allowed = SensitiveAccess.allowed(context) }

    fun apply(target: Boolean) {
        working = true
        problem = null
        scope.launch {
            val done = SensitiveAccess.set(context, target)
            allowed = SensitiveAccess.allowed(context)
            if (done && allowed == target) {
                app.links.notificationForwarder?.reconnect()
            } else {
                problem = "Android did not accept the change. Check that Shizuku is running."
            }
            working = false
        }
    }

    fun request(target: Boolean) {
        problem = null
        when (SensitiveAccess.shizuku()) {
            ShizukuState.Ready -> apply(target)
            ShizukuState.CanAsk -> {
                wanted = target
                Shizuku.requestPermission(SHIZUKU_REQUEST)
            }
            ShizukuState.Denied ->
                problem = "Shizuku is blocking Tether. Allow it in the Shizuku app."
            ShizukuState.Missing ->
                problem = "Shizuku is not running. Install it, start it, then try again."
        }
    }

    DisposableEffect(Unit) {
        val listener = Shizuku.OnRequestPermissionResultListener { code, result ->
            val target = wanted
            if (code == SHIZUKU_REQUEST && target != null) {
                wanted = null
                if (result == PackageManager.PERMISSION_GRANTED) {
                    apply(target)
                } else {
                    problem = "Shizuku did not give Tether permission."
                }
            }
        }
        Shizuku.addRequestPermissionResultListener(listener)
        onDispose { Shizuku.removeRequestPermissionResultListener(listener) }
    }

    SwitchRow(
        title = "Show sensitive notifications",
        summary = problem ?: when {
            working -> "Asking Shizuku"
            allowed -> "Sign-in codes and other hidden text reach your PCs. Turning off needs Shizuku"
            else -> "Off. Android hides sign-in codes from your PCs. Needs Shizuku to change"
        },
        enabled = allowed,
        onToggle = { enabled ->
            if (!working) {
                if (enabled) warning = true else request(false)
            }
        },
    )

    if (warning) {
        AlertDialog(
            onDismissRequest = { warning = false },
            properties = DialogProperties(securePolicy = OwnScreens.dialogPolicy),
            containerColor = MaterialTheme.colorScheme.background,
            title = { Text("Show sensitive notifications?", fontWeight = FontWeight.Bold) },
            text = {
                Text(
                    "Sign-in codes and other text Android hides will be sent to every paired PC " +
                        "and service. Anyone who can see them there could use a code to get into " +
                        "your accounts.",
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        warning = false
                        request(true)
                    },
                    shape = Corner,
                ) { Text("Show them", fontWeight = FontWeight.Bold) }
            },
            dismissButton = {
                TextButton(onClick = { warning = false }) {
                    Text("Cancel", color = MaterialTheme.colorScheme.onBackground)
                }
            },
        )
    }
}
