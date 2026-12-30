package dev.tether.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

private const val SENT_MS = 2_000L

@Composable
fun DebugScreen(app: TetherApp, access: Access, back: () -> Unit) {
    val statuses by app.links.statuses.collectAsState()
    val connected = statuses.values.count { it == Status.Connected }
    var blocked by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
        BackBar("Debug", back)
        Column(
            Modifier.padding(start = 20.dp, end = 20.dp, bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                when (connected) {
                    0 -> "No PC is connected, so these only show on this phone."
                    1 -> "Shows a real notification here and sends it to 1 connected PC."
                    else -> "Shows a real notification here and sends it to $connected connected PCs."
                },
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (blocked) {
                Text(
                    "Android is blocking Tether's notifications. Allow them, then try again.",
                    color = MaterialTheme.colorScheme.error,
                )
                SecondaryButton("Open app info", onClick = access.openAppInfo)
            }
        }
        Column(
            Modifier
                .weight(1f)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            for (kind in TestNotification.entries) {
                TestRow(kind) {
                    blocked = !sendTestNotification(app, kind)
                    if (blocked) access.askNotifications()
                    !blocked
                }
            }
        }
        SecondaryButton(
            "Clear test notifications",
            Modifier.padding(horizontal = 20.dp, vertical = 16.dp),
        ) { clearTestNotifications(app) }
    }
}

@Composable
private fun TestRow(kind: TestNotification, send: () -> Boolean) {
    var presses by remember { mutableIntStateOf(0) }
    var sent by remember { mutableStateOf(false) }
    LaunchedEffect(presses) {
        delay(SENT_MS)
        sent = false
    }
    Surface(color = LocalExtras.current.side, shape = Corner) {
        Row(
            Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button) {
                    sent = send()
                    presses++
                }
                .heightIn(min = 72.dp)
                .padding(horizontal = 20.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(kind.title, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                Text(
                    kind.summary,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    fontSize = 13.sp,
                )
            }
            Text(
                if (sent) "Sent" else "Send",
                color = MaterialTheme.colorScheme.primary,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}
