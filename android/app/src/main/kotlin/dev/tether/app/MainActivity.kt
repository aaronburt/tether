package dev.tether.app

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationManager
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf

class MainActivity : ComponentActivity() {
    private val app get() = application as TetherApp
    private val resumed = mutableIntStateOf(0)
    private val pendingScreenPcId = mutableStateOf<String?>(null)
    private val screenRequestNonce = mutableIntStateOf(0)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        handleScreenRequest(intent)
        setContent {
            val notifications = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestPermission(),
            ) { resumed.intValue++ }
            val localNetwork = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestMultiplePermissions(),
            ) {
                if (hasLocalNetworkAccess(this)) app.links.reconnect()
                resumed.intValue++
            }
            val callLog = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestMultiplePermissions(),
            ) { results ->
                val granted = results[Manifest.permission.READ_CALL_LOG] == true ||
                    hasPermission(Manifest.permission.READ_CALL_LOG)
                app.choices.shareCalls = granted
                if (hasPairingsOrLinks()) LinkService.refresh(this)
                resumed.intValue++
            }
            val photos = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestMultiplePermissions(),
            ) {
                app.choices.sharePhotos = hasPhotoAccess(this)
                if (hasPairingsOrLinks()) LinkService.refresh(this)
                resumed.intValue++
            }
            val sound = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestPermission(),
            ) {
                app.choices.shareSound = hasSoundAccess(this)
                if (hasPairingsOrLinks()) LinkService.refresh(this)
                resumed.intValue++
            }
            val callControl = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestMultiplePermissions(),
            ) {
                app.choices.allowCallControl = hasCallControlAccess(this)
                if (hasPairingsOrLinks()) LinkService.refresh(this)
                resumed.intValue++
            }
            val background = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestPermission(),
            ) { shareLocationIfAllowed() }
            val location = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestMultiplePermissions(),
            ) { results ->
                if (results.values.any { it } && !hasLocationAccess(this)) {
                    background.launch(Manifest.permission.ACCESS_BACKGROUND_LOCATION)
                } else {
                    shareLocationIfAllowed()
                }
            }
            val screenCapture = rememberLauncherForActivityResult(
                ActivityResultContracts.StartActivityForResult(),
            ) { result ->
                val pcId = pendingScreenPcId.value
                pendingScreenPcId.value = null
                val data = result.data
                if (result.resultCode == RESULT_OK && data != null && app.choices.allowScreen) {
                    ScreenShareService.start(this, result.resultCode, data, pcId)
                } else {
                    app.links.screenDenied(pcId)
                }
                resumed.intValue++
            }
            LaunchedEffect(screenRequestNonce.intValue) {
                if (screenRequestNonce.intValue == 0) return@LaunchedEffect
                if (!app.choices.allowScreen || ScreenShareService.active) {
                    pendingScreenPcId.value = null
                    return@LaunchedEffect
                }
                val manager = getSystemService(MediaProjectionManager::class.java)
                runCatching { screenCapture.launch(manager.createScreenCaptureIntent()) }
                    .onFailure { app.links.screenDenied(pendingScreenPcId.value) }
            }
            TetherScreen(
                app = app,
                resumed = resumed.intValue,
                access = Access(
                    notificationAccess = hasNotificationAccess(),
                    unrestricted = getSystemService(PowerManager::class.java)
                        .isIgnoringBatteryOptimizations(packageName),
                    callLogAccess = hasPermission(Manifest.permission.READ_CALL_LOG),
                    contactsAccess = hasPermission(Manifest.permission.READ_CONTACTS),
                    locationAccess = hasLocationAccess(this),
                    askLocation = {
                        location.launch(
                            arrayOf(
                                Manifest.permission.ACCESS_FINE_LOCATION,
                                Manifest.permission.ACCESS_COARSE_LOCATION,
                            ),
                        )
                    },
                    openNotificationAccess = {
                        open(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                    },
                    openAppInfo = {
                        open(
                            Intent(
                                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                Uri.fromParts("package", packageName, null),
                            ),
                        )
                    },
                    askBattery = ::askBattery,
                    askNotifications = {
                        if (Build.VERSION.SDK_INT >= 33) {
                            notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
                        }
                    },
                    localNetworkAccess = hasLocalNetworkAccess(this),
                    askLocalNetwork = { localNetwork.launch(localNetworkPermissions()) },
                    askCallLog = {
                        callLog.launch(
                            arrayOf(
                                Manifest.permission.READ_CALL_LOG,
                                Manifest.permission.READ_CONTACTS,
                            ),
                        )
                    },
                    callControlAccess = hasCallControlAccess(this),
                    askCallControl = {
                        callControl.launch(
                            arrayOf(
                                Manifest.permission.READ_PHONE_STATE,
                                Manifest.permission.ANSWER_PHONE_CALLS,
                                Manifest.permission.READ_CALL_LOG,
                                Manifest.permission.READ_CONTACTS,
                            ),
                        )
                    },
                    dndAccess = hasDndAccess(this),
                    openDndAccess = {
                        open(Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS))
                    },
                    screenControlAccess = hasScreenControlAccess(this),
                    photoAccess = hasPhotoAccess(this),
                    selectedPhotosOnly = hasOnlySelectedPhotos(this),
                    askPhotos = { photos.launch(photoPermissions()) },
                    soundAccess = hasSoundAccess(this),
                    askSound = { sound.launch(Manifest.permission.RECORD_AUDIO) },
                    openAccessibilitySettings = {
                        open(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
                    },
                ),
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleScreenRequest(intent)
    }

    private fun handleScreenRequest(intent: Intent?) {
        if (intent?.action != ScreenShareService.ACTION_REQUEST_SCREEN) return
        val pcId = intent.getStringExtra(ScreenShareService.EXTRA_PC_ID)
        intent.action = null
        ScreenShareService.cancelRequestNotification(this)
        if (!app.choices.allowScreen || ScreenShareService.active) return
        pendingScreenPcId.value = pcId
        screenRequestNonce.intValue++
    }

    private fun shareLocationIfAllowed() {
        app.choices.shareLocation = hasLocationAccess(this)
        if (hasPairingsOrLinks()) LinkService.refresh(this)
        resumed.intValue++
    }

    override fun onResume() {
        super.onResume()
        resumed.intValue++
        if (hasPairingsOrLinks()) LinkService.refresh(this)
    }

    private fun hasPairingsOrLinks() =
        app.links.store.load().getOrNull()?.isNotEmpty() == true || app.links.hasActiveClients()

    private fun hasNotificationAccess() =
        getSystemService(NotificationManager::class.java).isNotificationListenerAccessGranted(
            ComponentName(this, NotificationForwarder::class.java),
        )

    private fun hasPermission(permission: String) =
        checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("BatteryLife")
    private fun askBattery() = open(
        Intent(
            Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
            Uri.fromParts("package", packageName, null),
        ),
    )

    private fun open(intent: Intent) {
        runCatching { startActivity(intent) }
    }
}
