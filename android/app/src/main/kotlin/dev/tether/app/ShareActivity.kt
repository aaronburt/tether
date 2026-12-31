package dev.tether.app

import android.content.Intent
import android.net.Uri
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
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.IntentCompat
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

private const val CONNECT_PATIENCE = 8_000L
private const val MOST_FILES = 100
private const val NAMES = 3

class ShareActivity : ComponentActivity() {
    private val app get() = application as TetherApp

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val text = intent
            ?.takeIf { it.action == Intent.ACTION_SEND }
            ?.getCharSequenceExtra(Intent.EXTRA_TEXT)
            ?.toString()
            .orEmpty()
        val plainText = intent?.type == "text/plain" && text.isNotBlank()
        val files = intent?.takeUnless { plainText }?.let(::sharedFiles).orEmpty()
        val pairings = app.links.store.load().getOrNull().orEmpty()
        val problem = when {
            pairings.isEmpty() -> "Pair a PC in Tether first."
            files.size > MOST_FILES -> "Share at most $MOST_FILES files at once."
            files.isNotEmpty() -> null
            text.isBlank() -> "There is nothing to send."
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
                val shown by produceState(text) {
                    if (files.isNotEmpty()) value = withContext(Dispatchers.IO) { listing(files) }
                }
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
                                shown,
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
                                        finishWith(
                                            if (files.isEmpty()) {
                                                sendText(pairing.id, name, text)
                                            } else {
                                                sendFiles(pairing.id, name, files)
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

    private fun listing(files: List<Uri>): String {
        val names = files.take(NAMES).map { sharedName(this, it) }
        val more = files.size - names.size
        return (names + listOfNotNull("and $more more".takeIf { more > 0 })).joinToString("\n")
    }

    private suspend fun connected(pcId: String) = withTimeoutOrNull(CONNECT_PATIENCE) {
        app.links.statuses.first { it[pcId] == Status.Connected }
    } != null

    private suspend fun sendText(pcId: String, name: String, text: String): String {
        val sent = CompletableDeferred<Boolean>()
        if (connected(pcId)) app.links.shareText(pcId, text, sent::complete) else sent.complete(false)
        return if (sent.await()) {
            "Sent to $name"
        } else {
            "$name did not confirm it. Check it is connected and up to date."
        }
    }

    private suspend fun sendFiles(pcId: String, name: String, files: List<Uri>): String {
        if (!connected(pcId)) return "$name is not connected."
        val opened = withContext(Dispatchers.IO) {
            files.mapNotNull { OutgoingFile.open(applicationContext, it) }
        }
        if (opened.isEmpty()) return "That could not be read."
        val started = CompletableDeferred<Boolean>()
        app.links.sendFiles(pcId, opened, started::complete)
        return when {
            !started.await() -> "$name cannot take files. Update Tether on it first."
            opened.size < files.size -> "Sending ${opened.size} of ${files.size} files to $name. The rest could not be read."
            else -> "Sending to $name"
        }
    }

    private fun finishWith(message: String) {
        Toast.makeText(applicationContext, message, Toast.LENGTH_LONG).show()
        finish()
    }
}

fun sharedFiles(intent: Intent): List<Uri> = when (intent.action) {
    Intent.ACTION_SEND ->
        listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))

    Intent.ACTION_SEND_MULTIPLE ->
        IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
            .orEmpty()

    else -> emptyList()
}
