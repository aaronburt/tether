package dev.tether.app

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.coroutines.resume

private const val CONNECT_PATIENCE = 8_000L

class ShareActivity : ComponentActivity() {
    private val app get() = application as TetherApp

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val text = intent
            ?.takeIf { it.action == Intent.ACTION_SEND }
            ?.getCharSequenceExtra(Intent.EXTRA_TEXT)
            ?.toString()
            .orEmpty()
        val pairings = app.links.store.load().getOrNull().orEmpty()
        val problem = when {
            pairings.isEmpty() -> "Pair a PC in Tether first."
            text.isBlank() -> "There is no text to send."
            !canShare(text) -> "That is too long to send."
            else -> null
        }
        if (problem != null) {
            finishWith(problem)
            return
        }
        LinkService.refresh(this)
        setContent {
            TetherTheme {
                val statuses by app.links.statuses.collectAsState()
                val scope = rememberCoroutineScope()
                var sending by remember { mutableStateOf<String?>(null) }
                AlertDialog(
                    onDismissRequest = ::finish,
                    properties = DialogProperties(securePolicy = OwnScreens.dialogPolicy),
                    containerColor = MaterialTheme.colorScheme.background,
                    title = { Text("Send to your PC", fontWeight = FontWeight.Bold) },
                    text = {
                        Column(
                            Modifier.verticalScroll(rememberScrollState()),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Text(
                                text,
                                maxLines = 4,
                                overflow = TextOverflow.Ellipsis,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            for (pairing in pairings) {
                                val name = pcLabel(app.choices, pairing)
                                val connected = statuses[pairing.id] == Status.Connected
                                val label = when {
                                    sending == pairing.id -> "Sending to $name"
                                    connected -> "Send to $name"
                                    else -> "Send to $name (not connected)"
                                }
                                SecondaryButton(label, enabled = sending == null) {
                                    sending = pairing.id
                                    scope.launch {
                                        val sent = send(pairing.id, text)
                                        finishWith(
                                            if (sent) {
                                                "Sent to $name"
                                            } else {
                                                "$name did not confirm it. Check it is connected and up to date."
                                            },
                                        )
                                    }
                                }
                            }
                        }
                    },
                    confirmButton = {},
                    dismissButton = {
                        TextButton(onClick = ::finish) {
                            Text("Cancel", color = MaterialTheme.colorScheme.onBackground)
                        }
                    },
                )
            }
        }
    }

    private suspend fun send(pcId: String, text: String): Boolean {
        val connected = withTimeoutOrNull(CONNECT_PATIENCE) {
            app.links.statuses.first { it[pcId] == Status.Connected }
        }
        if (connected == null) return false
        return suspendCancellableCoroutine { waiting ->
            app.links.shareText(pcId, text) { waiting.resume(it) }
        }
    }

    private fun finishWith(message: String) {
        Toast.makeText(applicationContext, message, Toast.LENGTH_LONG).show()
        finish()
    }
}
