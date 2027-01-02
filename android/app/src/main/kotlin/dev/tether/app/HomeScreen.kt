package dev.tether.app

import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogProperties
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

@Composable
fun HomeScreen(
    app: TetherApp,
    resumed: Int,
    access: Access,
    scroll: ScrollState,
    openCredits: () -> Unit,
    openDebug: () -> Unit,
    openDangerous: () -> Unit,
    chooseApps: () -> Unit,
) {
    val context = LocalContext.current
    var changes by remember { mutableStateOf(0) }
    var nameChanges by remember { mutableIntStateOf(0) }
    var problem by remember { mutableStateOf<String?>(null) }
    var removing by remember { mutableStateOf<Pairing?>(null) }
    var renaming by remember { mutableStateOf<Pairing?>(null) }
    val pairings = remember(changes, resumed) { app.links.store.load().getOrNull() }
    val announced by app.links.announcedNames.collectAsState()
    val names = remember(pairings, nameChanges, resumed, announced) {
        pairings.orEmpty().associate {
            it.id to (app.choices.pcName(it.id) ?: announced[it.id])
        }
    }
    val statuses by app.links.statuses.collectAsState()
    val scope = rememberCoroutineScope()
    var testing by remember { mutableStateOf(false) }
    var tested by remember { mutableStateOf<String?>(null) }
    var shareCalls by remember { mutableStateOf(app.choices.shareCalls) }
    var askedCallLogAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(resumed, access.callLogAccess) {
        shareCalls = app.choices.shareCalls
        if (access.callLogAccess) askedCallLogAt = -1
    }
    var sharePhotos by remember { mutableStateOf(app.choices.sharePhotos) }
    var askedPhotosAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(resumed, access.photoAccess) {
        sharePhotos = app.choices.sharePhotos
        if (access.photoAccess) askedPhotosAt = -1
    }
    val photosEnabled = sharePhotos && access.photoAccess
    val photosDenied = askedPhotosAt >= 0 && resumed > askedPhotosAt && !access.photoAccess
    var ringPhone by remember { mutableStateOf(app.choices.ringPhone) }
    var shareLocation by remember { mutableStateOf(app.choices.shareLocation) }
    var askedLocationAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(resumed, access.locationAccess) {
        shareLocation = app.choices.shareLocation
        if (access.locationAccess) askedLocationAt = -1
    }
    val locationEnabled = shareLocation && access.locationAccess
    val locationDenied =
        askedLocationAt >= 0 && resumed > askedLocationAt && !access.locationAccess
    var allowCallControl by remember { mutableStateOf(app.choices.allowCallControl) }
    var askedCallControlAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(resumed, access.callControlAccess) {
        allowCallControl = app.choices.allowCallControl
        if (access.callControlAccess) askedCallControlAt = -1
    }
    val callControlEnabled = allowCallControl && access.callControlAccess
    val callControlDenied =
        askedCallControlAt >= 0 && resumed > askedCallControlAt && !access.callControlAccess
    var allowDnd by remember { mutableStateOf(app.choices.allowDnd) }
    var askedDndAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(resumed, access.dndAccess) {
        if (askedDndAt >= 0 && access.dndAccess) {
            app.choices.allowDnd = true
            askedDndAt = -1
            if (pairings.orEmpty().isNotEmpty() || app.links.hasActiveClients()) {
                LinkService.refresh(context)
            }
        }
        allowDnd = app.choices.allowDnd
    }
    val dndEnabled = allowDnd && access.dndAccess
    val dndDenied = askedDndAt >= 0 && resumed > askedDndAt && !access.dndAccess
    var allowReply by remember { mutableStateOf(app.choices.allowReply) }
    var allowMedia by remember { mutableStateOf(app.choices.allowMedia) }
    var receiveText by remember { mutableStateOf(app.choices.receiveText) }
    var receiveFiles by remember { mutableStateOf(app.choices.receiveFiles) }
    var receiveClipboard by remember { mutableStateOf(app.choices.receiveClipboard) }
    var allowScreen by remember { mutableStateOf(app.choices.allowScreen) }
    var sharingLive by remember { mutableStateOf(ScreenShareService.active) }
    LaunchedEffect(resumed) {
        allowScreen = app.choices.allowScreen
        sharingLive = ScreenShareService.active
    }
    DisposableEffect(Unit) {
        val listener = {
            context.mainExecutor.execute { sharingLive = ScreenShareService.active }
        }
        ScreenShareService.onStateChange = listener
        onDispose {
            if (ScreenShareService.onStateChange === listener) {
                ScreenShareService.onStateChange = null
            }
        }
    }
    var shareSound by remember { mutableStateOf(app.choices.shareSound) }
    var askedSoundAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(resumed, access.soundAccess) {
        shareSound = app.choices.shareSound
        if (access.soundAccess) askedSoundAt = -1
    }
    val soundEnabled = shareSound && access.soundAccess
    val soundDenied = askedSoundAt >= 0 && resumed > askedSoundAt && !access.soundAccess
    var allowScreenControl by remember { mutableStateOf(app.choices.allowScreenControl) }
    var askedScreenControlAt by rememberSaveable { mutableIntStateOf(-1) }
    LaunchedEffect(resumed, access.screenControlAccess) {
        if (askedScreenControlAt >= 0 && access.screenControlAccess) {
            app.choices.allowScreenControl = true
            askedScreenControlAt = -1
            if (pairings.orEmpty().isNotEmpty() || app.links.hasActiveClients()) {
                LinkService.refresh(context)
            }
        }
        allowScreenControl = app.choices.allowScreenControl
    }
    val screenControlEnabled = allowScreenControl && access.screenControlAccess
    val screenControlDenied =
        askedScreenControlAt >= 0 && resumed > askedScreenControlAt && !access.screenControlAccess
    val callsEnabled = shareCalls && access.callLogAccess
    val callLogDenied = askedCallLogAt >= 0 && resumed > askedCallLogAt && !access.callLogAccess
    var askedLocalNetworkAt by rememberSaveable { mutableIntStateOf(-1) }
    val localNetworkDenied = askedLocalNetworkAt >= 0 && resumed > askedLocalNetworkAt
    val askLocalNetwork = {
        askedLocalNetworkAt = resumed
        access.askLocalNetwork()
    }
    val soft = MaterialTheme.colorScheme.onSurfaceVariant
    val extras = LocalExtras.current

    val scanner = rememberLauncherForActivityResult(ScanContract()) { result ->
        val code = result.contents ?: return@rememberLauncherForActivityResult
        val desktop = runCatching { readPairingCode(code) }.getOrElse {
            problem = "That is not a Tether pairing code."
            return@rememberLauncherForActivityResult
        }
        runCatching {
            val keys = generatePhoneKeys()
            app.links.store.add(code, keys.privateKey, keys.publicKey)
        }.onSuccess {
            problem = null
            changes++
            if (desktop.needsLocalNetwork && !access.localNetworkAccess) {
                askLocalNetwork()
            } else {
                access.askNotifications()
            }
            LinkService.refresh(context)
        }.onFailure {
            problem = "Could not save this pairing. Try again."
        }
    }
    val scan = {
        scanner.launch(
            ScanOptions()
                .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                .setCaptureActivity(ScanActivity::class.java)
                .setPrompt("")
                .setBeepEnabled(false),
        )
    }

    Column(Modifier.fillMaxSize()) {
        Column(
            Modifier
                .fillMaxWidth()
                .background(extras.deck)
                .statusBarsPadding()
                .padding(24.dp),
        ) {
            Text("Tether", color = extras.onDeck, fontSize = 32.sp, fontWeight = FontWeight.Bold)
            Text(summary(pairings), color = extras.dim)
        }
        Column(
            Modifier
                .weight(1f)
                .verticalScroll(scroll)
                .padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            if (!access.unrestricted) {
                Surface(color = extras.side, shape = Corner) {
                    Column(
                        Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text("Battery optimisation can cut the connection while the screen is off.")
                        SecondaryButton("Keep Tether running", onClick = access.askBattery)
                    }
                }
            }
            if (pairings == null) {
                Surface(color = extras.side, shape = Corner) {
                    Column(
                        Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            "Could not read your saved pairings right now. Your paired PCs have " +
                                "not been removed.",
                            color = MaterialTheme.colorScheme.error,
                        )
                        SecondaryButton("Try again") {
                            problem = null
                            changes++
                            LinkService.refresh(context)
                        }
                    }
                }
            } else if (pairings.isEmpty()) {
                Text("Open Tether on Windows to show its code, then scan it here.", color = soft)
                PrimaryButton("Scan the code on your PC", onClick = scan)
            } else {
                Text("Your PCs", color = soft, fontWeight = FontWeight.Medium)
                Column {
                    for (pairing in pairings) {
                        PcRow(
                            pairing = pairing,
                            customName = names[pairing.id],
                            status = statuses[pairing.id],
                            localNetworkAccess = access.localNetworkAccess,
                            allowLocalNetwork = if (localNetworkDenied) {
                                access.openAppInfo
                            } else {
                                askLocalNetwork
                            },
                            rename = { renaming = pairing },
                            unpair = { removing = pairing },
                        )
                        HorizontalDivider()
                    }
                }
                SecondaryButton("Pair another PC", onClick = scan)
                SecondaryButton("Send test notification", enabled = !testing) {
                    testing = true
                    tested = null
                    scope.launch {
                        tested = sendTest(app, pairings.size)
                        testing = false
                    }
                }
                tested?.let { Text(it, color = soft) }
            }
            Text("Your PCs can", color = soft, fontWeight = FontWeight.Medium)
            SwitchRow(
                title = "Ring this phone",
                summary = if (ringPhone) {
                    "Plays your alarm sound, even on silent"
                } else {
                    "Off. A PC cannot make this phone ring"
                },
                enabled = ringPhone,
                onToggle = { enabled ->
                    app.choices.ringPhone = enabled
                    ringPhone = enabled
                    if (enabled) access.askNotifications()
                    LinkService.refresh(context)
                },
            )
            SwitchRow(
                title = "Share location",
                summary = if (locationEnabled) {
                    "Sent only when a PC asks"
                } else {
                    "Needs location set to \"Allow all the time\""
                },
                enabled = locationEnabled,
                denied = locationDenied,
                openAppInfo = access.openAppInfo,
                onToggle = { enabled ->
                    if (enabled && !access.locationAccess) {
                        askedLocationAt = resumed
                        access.askLocation()
                    } else {
                        app.choices.shareLocation = enabled
                        shareLocation = enabled
                        askedLocationAt = -1
                        LinkService.refresh(context)
                    }
                },
            )
            SwitchRow(
                title = "Share call log",
                summary = when {
                    callsEnabled && !access.contactsAccess ->
                        "Sharing phone numbers only — Contacts access is off"

                    callsEnabled -> "Sharing your latest 50 calls"
                    else -> "Send your latest 50 calls to your PCs"
                },
                enabled = callsEnabled,
                denied = callLogDenied,
                openAppInfo = access.openAppInfo,
                onToggle = { enabled ->
                    if (enabled && !access.callLogAccess) {
                        askedCallLogAt = resumed
                        access.askCallLog()
                    } else {
                        app.choices.shareCalls = enabled
                        shareCalls = enabled
                        askedCallLogAt = -1
                        LinkService.refresh(context)
                    }
                },
            )
            SwitchRow(
                title = "Share recent photos",
                summary = when {
                    photosEnabled && access.selectedPhotosOnly ->
                        "PCs see only the photos you picked for Tether"

                    photosEnabled -> "PCs can see and save your latest 48 pictures"
                    else -> "Off. A PC cannot see your pictures"
                },
                enabled = photosEnabled,
                denied = photosDenied,
                openAppInfo = access.openAppInfo,
                onToggle = { enabled ->
                    if (enabled && !access.photoAccess) {
                        askedPhotosAt = resumed
                        access.askPhotos()
                    } else {
                        app.choices.sharePhotos = enabled
                        sharePhotos = enabled
                        askedPhotosAt = -1
                        LinkService.refresh(context)
                    }
                },
            )
            SwitchRow(
                title = "Allow call control",
                summary = when {
                    callControlEnabled && !access.callLogAccess ->
                        "PCs can decline or silence calls, without the number — Call log access is off"

                    callControlEnabled -> "PCs see who's calling and can decline or silence it"
                    else -> "Off. A PC cannot see or stop an incoming call"
                },
                enabled = callControlEnabled,
                denied = callControlDenied,
                openAppInfo = access.openAppInfo,
                onToggle = { enabled ->
                    if (enabled && !access.callControlAccess) {
                        askedCallControlAt = resumed
                        access.askCallControl()
                    } else {
                        app.choices.allowCallControl = enabled
                        allowCallControl = enabled
                        askedCallControlAt = -1
                        LinkService.refresh(context)
                    }
                },
            )
            SwitchRow(
                title = "Allow Do not disturb control",
                summary = when {
                    dndEnabled -> "PCs can turn Do not disturb on and off"
                    !access.dndAccess -> "Needs Do not disturb access in Android settings"
                    else -> "Off. A PC cannot change Do not disturb"
                },
                enabled = dndEnabled,
                denied = dndDenied,
                openAppInfo = access.openAppInfo,
                onToggle = { enabled ->
                    if (enabled && !access.dndAccess) {
                        askedDndAt = resumed
                        access.openDndAccess()
                    } else {
                        app.choices.allowDnd = enabled
                        allowDnd = enabled
                        askedDndAt = -1
                        LinkService.refresh(context)
                    }
                },
            )
            SwitchRow(
                title = "Allow replies from PCs",
                summary = if (allowReply) {
                    "A PC can answer notifications that have a reply button"
                } else {
                    "Off. A PC cannot reply for you"
                },
                enabled = allowReply,
                onToggle = { enabled ->
                    app.choices.allowReply = enabled
                    allowReply = enabled
                    LinkService.refresh(context)
                },
            )
            SwitchRow(
                title = "Allow media controls",
                summary = "Share track details and artwork from any player. Paired PCs can control playback and volume",
                enabled = allowMedia,
                onToggle = { enabled ->
                    app.choices.allowMedia = enabled
                    allowMedia = enabled
                    app.links.refreshMedia()
                },
            )
            SwitchRow(
                title = "Receive links and text",
                summary = if (receiveText) {
                    "Arrives as a notification. Nothing opens by itself"
                } else {
                    "Off. A PC cannot send links or text to this phone"
                },
                enabled = receiveText,
                onToggle = { enabled ->
                    app.choices.receiveText = enabled
                    receiveText = enabled
                    if (enabled) access.askNotifications()
                    LinkService.refresh(context)
                },
            )
            SwitchRow(
                title = "Receive files",
                summary = if (receiveFiles) {
                    "Saved in Downloads. Nothing opens by itself"
                } else {
                    "Off. A PC cannot send files to this phone"
                },
                enabled = receiveFiles,
                onToggle = { enabled ->
                    app.choices.receiveFiles = enabled
                    receiveFiles = enabled
                    if (enabled) access.askNotifications()
                    LinkService.refresh(context)
                },
            )
            SwitchRow(
                title = "Receive clipboard",
                summary = if (receiveClipboard) {
                    "Text a PC copies replaces what you copied here"
                } else {
                    "Off. A PC cannot change this phone's clipboard"
                },
                enabled = receiveClipboard,
                onToggle = { enabled ->
                    app.choices.receiveClipboard = enabled
                    receiveClipboard = enabled
                    LinkService.refresh(context)
                },
            )
            SwitchRow(
                title = "Allow screen sharing",
                summary = when {
                    sharingLive -> "Sharing your screen right now"
                    allowScreen -> "A PC can ask to view your screen. Android asks every time"
                    else -> "Off. A PC cannot ask to view your screen"
                },
                enabled = allowScreen,
                onToggle = { enabled ->
                    app.choices.allowScreen = enabled
                    allowScreen = enabled
                    if (enabled) access.askNotifications()
                    else {
                        ScreenShareService.stop(context)
                        sharingLive = false
                    }
                    LinkService.refresh(context)
                },
            )
            if (sharingLive) {
                SecondaryButton("Stop sharing screen") {
                    ScreenShareService.stop(context)
                    sharingLive = false
                }
            }
            SwitchRow(
                title = "Share phone sound",
                summary = when {
                    soundEnabled && !allowScreen -> "Turn on Allow screen sharing to use sound"
                    soundEnabled ->
                        "While you share your screen, music, videos and games play on the PC instead"

                    access.soundAccess -> "Off. A PC sees your screen without sound"
                    else ->
                        "Off. Android asks to record audio for this. Tether never uses the microphone"
                },
                enabled = soundEnabled,
                denied = soundDenied,
                openAppInfo = access.openAppInfo,
                onToggle = { enabled ->
                    if (enabled && !access.soundAccess) {
                        askedSoundAt = resumed
                        access.askSound()
                    } else {
                        app.choices.shareSound = enabled
                        shareSound = enabled
                        askedSoundAt = -1
                        LinkService.refresh(context)
                    }
                },
            )
            OpenRow(
                title = "Choose where sound plays",
                summary = "Play music, videos and games on a PC instead of this phone, " +
                    "without sharing your screen",
            ) { context.startActivity(Intent(context, SoundActivity::class.java)) }
            SwitchRow(
                title = "Allow screen control",
                summary = when {
                    screenControlEnabled && !allowScreen ->
                        "Turn on Allow screen sharing to use control"

                    screenControlEnabled ->
                        "Works only while sharing is live. Cannot tap or type inside Tether"

                    !access.screenControlAccess ->
                        "Needs Accessibility access in Android settings"

                    else -> "Off. Watching is view only"
                },
                enabled = screenControlEnabled,
                denied = screenControlDenied,
                openAppInfo = access.openAppInfo,
                onToggle = { enabled ->
                    if (enabled && !access.screenControlAccess) {
                        askedScreenControlAt = resumed
                        access.openAccessibilitySettings()
                    } else {
                        app.choices.allowScreenControl = enabled
                        allowScreenControl = enabled
                        askedScreenControlAt = -1
                        LinkService.refresh(context)
                    }
                },
            )
            OpenRow("Credits", "The projects whose code Tether uses", open = openCredits)
            OpenRow("Debug", "Send test notifications to your PCs", open = openDebug)
            DangerousRow(app, resumed, openDangerous)
        }
        Column(
            Modifier
                .navigationBarsPadding()
                .padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            AppsRow(app, resumed, chooseApps)
        }
    }

    renaming?.let { pairing ->
        RenameDialog(
            pairing = pairing,
            initial = names[pairing.id].orEmpty(),
            cancel = { renaming = null },
            save = { updated ->
                app.choices.setPcName(pairing.id, updated)
                nameChanges++
                renaming = null
            },
        )
    }

    removing?.let { pairing ->
        UnpairSheet(
            name = displayName(pairing, names[pairing.id]),
            keep = { removing = null },
            unpair = {
                runCatching { app.links.store.remove(pairing.id) }
                    .onSuccess {
                        app.choices.removePcName(pairing.id)
                        removing = null
                        tested = null
                        problem = null
                        changes++
                        nameChanges++
                        LinkService.refresh(context)
                    }
                    .onFailure {
                        removing = null
                        problem = "Could not update saved pairings. Try again."
                    }
            },
        )
    }
}

private fun summary(pairings: List<Pairing>?) = when {
    pairings == null -> "Saved pairings could not be read"
    pairings.isEmpty() -> "No PC paired yet"
    pairings.size == 1 -> "Sending notifications to your PC"
    else -> "Sending notifications to your PCs"
}

private fun defaultName(pairing: Pairing) =
    "PC " + runCatching { readPairingCode(pairing.code).fingerprint }.getOrDefault("")

private fun displayName(pairing: Pairing, custom: String?) =
    custom?.trim()?.takeIf { it.isNotEmpty() } ?: defaultName(pairing)

internal fun pcLabel(choices: Choices, pairing: Pairing) =
    displayName(pairing, choices.pcName(pairing.id) ?: choices.announcedNames[pairing.id])

@Composable
private fun PcRow(
    pairing: Pairing,
    customName: String?,
    status: Status?,
    localNetworkAccess: Boolean,
    allowLocalNetwork: () -> Unit,
    rename: () -> Unit,
    unpair: () -> Unit,
) {
    val title = remember(pairing.id, customName) { displayName(pairing, customName) }
    val soft = MaterialTheme.colorScheme.onSurfaceVariant
    val linked = status == Status.Connected
    val blocked = !linked && !localNetworkAccess && remember(pairing.id) { needsLocalNetwork(pairing) }
    Column(
        Modifier.fillMaxWidth().padding(vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Cord(
                if (linked) "M6 12C20 22 36 22 50 12" else "M6 12q8 8 16 7M50 12q-8 8-16 7",
                if (linked) Brand else soft,
                56,
                24,
                4f,
                listOf(6 to 12, 50 to 12),
            )
            Column(Modifier.weight(1f)) {
                Text(title, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                Text(words(status), color = soft, fontSize = 13.sp)
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(start = 68.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedButton(
                onClick = rename,
                shape = RoundedCornerShape(4.dp),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                colors = ButtonDefaults.outlinedButtonColors(
                    contentColor = MaterialTheme.colorScheme.onBackground,
                ),
            ) { Text("Rename") }
            OutlinedButton(
                onClick = unpair,
                shape = RoundedCornerShape(4.dp),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
                colors = ButtonDefaults.outlinedButtonColors(
                    contentColor = MaterialTheme.colorScheme.onBackground,
                ),
            ) { Text("Unpair") }
        }
        if (blocked) {
            Column(
                Modifier.fillMaxWidth().padding(start = 68.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    "Android keeps Tether off your home network. Allow nearby devices to reach " +
                        "this PC there.",
                    color = MaterialTheme.colorScheme.error,
                    fontSize = 13.sp,
                )
                SecondaryButton("Allow nearby devices", onClick = allowLocalNetwork)
            }
        }
    }
}

private fun needsLocalNetwork(pairing: Pairing) =
    runCatching { readPairingCode(pairing.code).needsLocalNetwork }.getOrDefault(false)

@Composable
private fun RenameDialog(
    pairing: Pairing,
    initial: String,
    cancel: () -> Unit,
    save: (String) -> Unit,
) {
    val fallback = remember(pairing.id) { defaultName(pairing) }
    var draft by remember(pairing.id) { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = cancel,
        properties = DialogProperties(securePolicy = OwnScreens.dialogPolicy),
        containerColor = MaterialTheme.colorScheme.background,
        title = { Text("Rename PC", fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = draft,
                    onValueChange = { draft = it.filter { ch -> ch != '\n' && ch != '\r' }.take(64) },
                    label = { Text("Name") },
                    placeholder = { Text(fallback) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    "Leave blank to use $fallback.",
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    fontSize = 13.sp,
                )
            }
        },
        confirmButton = {
            Button(
                onClick = { save(draft) },
                shape = Corner,
            ) { Text("Save", fontWeight = FontWeight.Bold) }
        },
        dismissButton = {
            TextButton(onClick = cancel) {
                Text("Cancel", color = MaterialTheme.colorScheme.onBackground)
            }
        },
    )
}

@Composable
internal fun SwitchRow(
    title: String,
    summary: String,
    enabled: Boolean,
    onToggle: (Boolean) -> Unit,
    denied: Boolean = false,
    openAppInfo: () -> Unit = {},
) {
    val extras = LocalExtras.current
    val soft = MaterialTheme.colorScheme.onSurfaceVariant
    Surface(color = extras.side, shape = Corner) {
        Column {
            Row(
                Modifier
                    .fillMaxWidth()
                    .toggleable(value = enabled, role = Role.Switch, onValueChange = onToggle)
                    .heightIn(min = 72.dp)
                    .padding(horizontal = 20.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Column(Modifier.weight(1f)) {
                    Text(title, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                    Text(summary, color = soft, fontSize = 13.sp)
                }
                Switch(
                    checked = enabled,
                    onCheckedChange = null,
                    colors = SwitchDefaults.colors(
                        checkedTrackColor = Brand,
                        checkedThumbColor = extras.deck,
                    ),
                )
            }
            if (denied) {
                Column(
                    Modifier.padding(start = 20.dp, end = 20.dp, bottom = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        "If Android blocks it, open the app's info page, choose \"Allow " +
                            "restricted settings\" from the menu and try again.",
                        color = soft,
                        fontSize = 13.sp,
                    )
                    SecondaryButton("Open app info", onClick = openAppInfo)
                }
            }
        }
    }
}

@Composable
private fun AppsRow(app: TetherApp, resumed: Int, open: () -> Unit) {
    val summary = remember(resumed) {
        val count = app.choices.chosen.size
        when {
            app.choices.allApps -> "All apps except Tether"
            count == 0 -> "None chosen, so nothing is forwarded yet"
            count == 1 -> "1 app chosen"
            else -> "$count apps chosen"
        }
    }
    OpenRow("Apps to mirror", summary, open = open)
}

@Composable
private fun DangerousRow(app: TetherApp, resumed: Int, open: () -> Unit) {
    val sensitive = remember(resumed) { SensitiveAccess.allowed(app) }
    val clipboard = remember(resumed) { app.choices.shareClipboard }
    OpenRow(
        title = "Dangerous",
        summary = when {
            sensitive && clipboard -> "Sensitive notifications and clipboard sharing are on"
            sensitive -> "Sensitive notifications are on"
            clipboard -> "Clipboard sharing is on"
            else -> "Settings that need Shizuku"
        },
        titleColor = MaterialTheme.colorScheme.error,
        open = open,
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun UnpairSheet(name: String, keep: () -> Unit, unpair: () -> Unit) {
    ModalBottomSheet(
        onDismissRequest = keep,
        properties = ModalBottomSheetProperties(securePolicy = OwnScreens.dialogPolicy),
        containerColor = MaterialTheme.colorScheme.background,
    ) {
        Column(
            Modifier.padding(start = 24.dp, end = 24.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Unpair $name?", fontSize = 22.sp, fontWeight = FontWeight.Bold)
            Text(
                "It stops getting your notifications. Unpair on the PC too, so it can show a " +
                    "new code.",
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Button(
                onClick = unpair,
                modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                shape = Corner,
                colors = ButtonDefaults.buttonColors(
                    containerColor = Danger,
                    contentColor = Color.White,
                ),
            ) { Text("Unpair", fontWeight = FontWeight.Bold) }
            SecondaryButton("Keep paired", onClick = keep)
        }
    }
}

private suspend fun sendTest(app: TetherApp, paired: Int): String {
    val targets = app.links.statuses.value.filterValues { it == Status.Connected }.keys
    if (targets.isEmpty()) return "Not sent, because no PC is connected."
    val now = System.currentTimeMillis()
    appIcon(app, app.packageName)?.let { app.links.icon("Tether", it) }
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
    return "Test received by $confirmed of $paired paired " + if (paired == 1) "PC." else "PCs."
}

private fun words(status: Status?) = when (status) {
    Status.Connected -> "Connected"
    Status.WaitingForDesktop -> "Offline. It misses anything sent until it is back."
    Status.Refused -> "The relay refused this pairing. Unpair and scan a new code."
    Status.Connecting -> "Connecting"
    null -> "Not running"
}
