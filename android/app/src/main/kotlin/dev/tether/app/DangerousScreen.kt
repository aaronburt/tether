package dev.tether.app

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties

@Composable
fun DangerousScreen(app: TetherApp, resumed: Int, back: () -> Unit) {
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        BackBar("Dangerous", back)
        Column(
            Modifier
                .verticalScroll(rememberScrollState())
                .navigationBarsPadding()
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                "These settings use Shizuku to get past limits Android sets to protect you. " +
                    "Leave them off unless you need them.",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (SensitiveAccess.supported) SensitiveRow(app, resumed)
            ClipboardRow(app, resumed)
        }
    }
}

@Composable
internal fun DangerDialog(
    title: String,
    text: String,
    confirm: String,
    cancel: () -> Unit,
    accept: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = cancel,
        properties = DialogProperties(securePolicy = OwnScreens.dialogPolicy),
        containerColor = MaterialTheme.colorScheme.background,
        title = { Text(title, fontWeight = FontWeight.Bold) },
        text = { Text(text) },
        confirmButton = {
            Button(onClick = accept, shape = Corner) { Text(confirm, fontWeight = FontWeight.Bold) }
        },
        dismissButton = {
            TextButton(onClick = cancel) {
                Text("Cancel", color = MaterialTheme.colorScheme.onBackground)
            }
        },
    )
}
