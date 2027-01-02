package dev.tether.app

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext

private const val CLIPBOARD_REQUEST = 2

@Composable
fun ClipboardRow(app: TetherApp, resumed: Int) {
    val context = LocalContext.current
    var shared by remember(resumed) { mutableStateOf(app.choices.shareClipboard) }
    val running by app.links.clipboard.running.collectAsState()
    var warning by rememberSaveable { mutableStateOf(false) }
    var problem by rememberSaveable { mutableStateOf<String?>(null) }

    fun set(share: Boolean) {
        problem = null
        app.choices.shareClipboard = share
        shared = share
        LinkService.refresh(context)
    }

    val askShizuku = rememberShizukuRequest(
        CLIPBOARD_REQUEST,
        granted = { set(true) },
        refused = { problem = it },
    )

    SwitchRow(
        title = "Share clipboard",
        summary = problem ?: when {
            !shared -> "Off. What you copy stays on this phone. Needs Shizuku"
            running -> "On. Text you copy goes to your PCs"
            !app.links.hasActiveClients() -> "On once a PC is paired"
            shizukuState() == ShizukuState.Ready -> "Starting"
            else -> "Waiting for Shizuku. Start it to share again"
        },
        enabled = shared,
        onToggle = { enabled -> if (enabled) warning = true else set(false) },
    )

    if (warning) {
        DangerDialog(
            title = "Share clipboard?",
            text = "Text you copy on this phone will be sent to every paired PC that syncs its " +
                "clipboard. Tether skips what apps mark as sensitive, which most password " +
                "managers do, but not every app marks its passwords. Android may say \"Shell " +
                "pasted from your clipboard\" each time.",
            confirm = "Share it",
            cancel = { warning = false },
            accept = {
                warning = false
                askShizuku()
            },
        )
    }
}
