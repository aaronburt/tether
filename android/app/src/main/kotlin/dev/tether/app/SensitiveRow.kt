package dev.tether.app

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.launch

private const val SENSITIVE_REQUEST = 1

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

    val askShizuku = rememberShizukuRequest(
        SENSITIVE_REQUEST,
        granted = { wanted?.let(::apply) },
        refused = { problem = it },
    )

    fun request(target: Boolean) {
        problem = null
        wanted = target
        askShizuku()
    }

    SwitchRow(
        title = "Show sensitive notifications",
        summary = problem ?: when {
            working -> "Asking Shizuku"
            allowed -> "On. Sign-in codes reach your PCs. Turning off needs Shizuku"
            else -> "Off. Sign-in codes stay hidden. Needs Shizuku"
        },
        enabled = allowed,
        onToggle = { enabled ->
            if (!working) {
                if (enabled) warning = true else request(false)
            }
        },
    )

    if (warning) {
        DangerDialog(
            title = "Show sensitive notifications?",
            text = "Sign-in codes and other text Android hides will be sent to every paired PC " +
                "and service. Anyone who can see them there could use a code to get into " +
                "your accounts.",
            confirm = "Show them",
            cancel = { warning = false },
            accept = {
                warning = false
                request(true)
            },
        )
    }
}
