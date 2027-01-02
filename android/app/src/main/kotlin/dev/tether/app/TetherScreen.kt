package dev.tether.app

import android.app.Activity
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Surface
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat

data class Access(
    val notificationAccess: Boolean,
    val unrestricted: Boolean,
    val callLogAccess: Boolean,
    val contactsAccess: Boolean,
    val openNotificationAccess: () -> Unit,
    val openAppInfo: () -> Unit,
    val askBattery: () -> Unit,
    val askNotifications: () -> Unit,
    val localNetworkAccess: Boolean,
    val askLocalNetwork: () -> Unit,
    val askCallLog: () -> Unit,
    val locationAccess: Boolean,
    val askLocation: () -> Unit,
    val callControlAccess: Boolean,
    val askCallControl: () -> Unit,
    val dndAccess: Boolean,
    val openDndAccess: () -> Unit,
    val screenControlAccess: Boolean,
    val openAccessibilitySettings: () -> Unit,
    val photoAccess: Boolean,
    val selectedPhotosOnly: Boolean,
    val askPhotos: () -> Unit,
    val soundAccess: Boolean,
    val askSound: () -> Unit,
)

private enum class Page { Home, Apps, Credits, Debug, Dangerous }

@Composable
fun TetherScreen(app: TetherApp, resumed: Int, access: Access) {
    TetherTheme {
        var page by rememberSaveable { mutableStateOf(Page.Home) }
        val scroll = rememberScrollState()
        val goHome = { page = Page.Home }
        val home = access.notificationAccess && page == Page.Home
        val night = isSystemInDarkTheme()
        val view = LocalView.current
        SideEffect {
            val window = (view.context as Activity).window
            WindowCompat.getInsetsController(window, view).isAppearanceLightStatusBars =
                !night && !home
        }
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            if (!access.notificationAccess) {
                AccessScreen(access)
            } else {
                BackHandler(enabled = page != Page.Home, onBack = goHome)
                when (page) {
                    Page.Home -> HomeScreen(
                        app = app,
                        resumed = resumed,
                        access = access,
                        scroll = scroll,
                        openCredits = { page = Page.Credits },
                        openDebug = { page = Page.Debug },
                        openDangerous = { page = Page.Dangerous },
                        chooseApps = { page = Page.Apps },
                    )
                    Page.Apps -> AppsScreen(app, goHome)
                    Page.Credits -> CreditsScreen(goHome)
                    Page.Debug -> DebugScreen(app, access, goHome)
                    Page.Dangerous -> DangerousScreen(app, resumed, goHome)
                }
            }
        }
    }
}
