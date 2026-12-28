package dev.tether.app

import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.tether_core.Notification
import uniffi.tether_core.generatePhoneKeys
import uniffi.tether_core.readPairingCode

data class Access(
    val notificationAccess: Boolean,
    val unrestricted: Boolean,
    val openNotificationAccess: () -> Unit,
    val openAppInfo: () -> Unit,
    val askBattery: () -> Unit,
    val askNotifications: () -> Unit,
)

@Composable
fun TetherScreen(app: TetherApp, resumed: Int, access: Access) {
    val colors = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()
    MaterialTheme(colorScheme = colors) {
        var tab by rememberSaveable { mutableStateOf(0) }
        Scaffold(
            topBar = {
                PrimaryTabRow(selectedTabIndex = tab, modifier = Modifier.statusBarsPadding()) {
                    listOf("Desktops", "Apps").forEachIndexed { index, title ->
                        Tab(
                            selected = tab == index,
                            onClick = { tab = index },
                            text = { Text(title) },
                        )
                    }
                }
            },
        ) { insets ->
            val modifier = Modifier.padding(insets).padding(horizontal = 16.dp).fillMaxWidth()
            if (tab == 0) {
                Desktops(app, resumed, access, { tab = 1 }, modifier)
            } else {
                Apps(app, modifier)
            }
        }
    }
}

@Composable
private fun Desktops(
    app: TetherApp,
    resumed: Int,
    access: Access,
    chooseApps: () -> Unit,
    modifier: Modifier,
) {
    val context = LocalContext.current
    var changes by remember { mutableStateOf(0) }
    var problem by remember { mutableStateOf<String?>(null) }
    var removing by remember { mutableStateOf<Pairing?>(null) }
    val pairings = remember(changes, resumed) { app.links.store.load() }
    val statuses by app.links.statuses.collectAsState()
    val nothingChosen = remember(resumed) { !app.choices.allApps && app.choices.chosen.isEmpty() }
    val scope = rememberCoroutineScope()
    var testing by remember { mutableStateOf(false) }
    var tested by remember { mutableStateOf<String?>(null) }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { result ->
        val code = result.contents ?: return@rememberLauncherForActivityResult
        runCatching {
            readPairingCode(code)
            val keys = generatePhoneKeys()
            app.links.store.add(code, keys.privateKey, keys.publicKey)
        }.onSuccess {
            problem = null
            changes++
            access.askNotifications()
            LinkService.refresh(context)
        }.onFailure {
            problem = "That is not a Tether pairing code."
        }
    }

    Column(
        modifier.verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (!access.notificationAccess) {
            Text(
                "Tether needs notification access. If Android blocks it, open the app's " +
                    "info page, choose \"Allow restricted settings\" from the menu and try again.",
                Modifier.padding(top = 16.dp),
            )
            Button(onClick = access.openNotificationAccess) { Text("Allow notification access") }
            TextButton(onClick = access.openAppInfo) { Text("Open app info") }
        }
        if (!access.unrestricted) {
            Text("Battery optimisation can cut the connection while the screen is off.")
            OutlinedButton(onClick = access.askBattery) { Text("Keep Tether running") }
        }
        problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        if (pairings.isEmpty()) {
            Text("No desktops yet.", Modifier.padding(top = 16.dp))
        }
        if (pairings.isNotEmpty() && nothingChosen) {
            Text("No apps are chosen, so none of your notifications are forwarded.")
            OutlinedButton(onClick = chooseApps) { Text("Choose apps") }
        }
        for (pairing in pairings) {
            val summary = remember(pairing.id) { runCatching { readPairingCode(pairing.code) } }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Desktop ${summary.getOrNull()?.fingerprint.orEmpty()}")
                    Text(
                        words(statuses[pairing.id]),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                TextButton(onClick = { removing = pairing }) { Text("Unpair") }
            }
        }
        Button(
            onClick = {
                scanner.launch(
                    ScanOptions()
                        .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                        .setPrompt("Scan the code shown on your desktop")
                        .setBeepEnabled(false),
                )
            },
        ) { Text("Scan a desktop's code") }
        if (pairings.isNotEmpty()) {
            OutlinedButton(
                enabled = !testing,
                onClick = {
                    testing = true
                    tested = null
                    scope.launch {
                        tested = sendTest(app, pairings.size)
                        testing = false
                    }
                },
            ) { Text("Send test notification") }
            tested?.let { Text(it) }
        }
    }

    removing?.let { pairing ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text("Unpair this desktop?") },
            text = { Text("Unpair on the desktop too, so it can show a new code.") },
            confirmButton = {
                TextButton(
                    onClick = {
                        app.links.store.remove(pairing.id)
                        removing = null
                        changes++
                        LinkService.refresh(context)
                    },
                ) { Text("Unpair") }
            },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Cancel") } },
        )
    }
}

private suspend fun sendTest(app: TetherApp, paired: Int): String {
    val targets = app.links.statuses.value.filterValues { it == Status.Connected }.keys
    if (targets.isEmpty()) return "Not sent, because no desktop is connected."
    val now = System.currentTimeMillis()
    app.links.notify(
        Notification("tether-test-$now", "Tether", "Test notification", "Sent from your phone", now),
    )
    var confirmed = 0
    withTimeoutOrNull(5000) {
        while (confirmed < targets.size) {
            delay(200)
            confirmed = withContext(Dispatchers.IO) { app.links.confirmed(targets) }
        }
    }
    return "Test received by $confirmed of $paired paired " +
        if (paired == 1) "desktop." else "desktops."
}

private fun words(status: Status?) = when (status) {
    Status.Connected -> "Connected"
    Status.WaitingForDesktop -> "Waiting for the desktop"
    Status.Refused -> "The relay refused this pairing"
    Status.Connecting -> "Connecting"
    null -> "Not running"
}

private data class Installed(val name: String, val label: String)

@Composable
private fun Apps(app: TetherApp, modifier: Modifier) {
    val context = LocalContext.current
    var all by remember { mutableStateOf(app.choices.allApps) }
    var chosen by remember { mutableStateOf(app.choices.chosen) }
    val installed by produceState(emptyList<Installed>()) {
        value = withContext(Dispatchers.IO) {
            val manager = context.packageManager
            val launchable = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            manager.queryIntentActivities(launchable, 0)
                .map { Installed(it.activityInfo.packageName, it.loadLabel(manager).toString()) }
                .filter { it.name != context.packageName }
                .distinctBy { it.name }
                .sortedBy { it.label.lowercase() }
        }
    }

    LazyColumn(modifier) {
        item {
            Row(
                Modifier.fillMaxWidth().padding(vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("All apps except Tether", Modifier.weight(1f))
                Switch(
                    checked = all,
                    onCheckedChange = {
                        all = it
                        app.choices.allApps = it
                    },
                )
            }
        }
        items(installed, key = { it.name }) { item ->
            val toggle = {
                chosen = if (item.name in chosen) chosen - item.name else chosen + item.name
                app.choices.chosen = chosen
            }
            Row(
                Modifier.fillMaxWidth().clickable(enabled = !all, onClick = toggle),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(
                    checked = all || item.name in chosen,
                    enabled = !all,
                    onCheckedChange = { toggle() },
                )
                Text(item.label)
            }
        }
    }
}
