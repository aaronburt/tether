package dev.tether.app

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun AccessScreen(access: Access) {
    val soft = MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(28.dp)) {
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Cord(
                "M6 12C36 12 34 48 70 46S100 16 134 18",
                LocalExtras.current.cord,
                140,
                56,
                6f,
                listOf(134 to 18),
                Modifier.padding(top = 32.dp, bottom = 16.dp),
            )
            Text(
                "See your phone's notifications on your PC",
                fontSize = 36.sp,
                lineHeight = 40.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                "Android has to let Tether read them first. They're encrypted on this phone " +
                    "before they leave it.",
                color = soft,
                fontSize = 17.sp,
            )
            Text("On the next screen, turn on Tether in the list, then come back here.", color = soft)
            Text(
                "If Android blocks it, open the app's info page, choose \"Allow restricted " +
                    "settings\" from the menu and try again.",
                color = soft,
            )
        }
        PrimaryButton("Allow notification access", onClick = access.openNotificationAccess)
        TextButton(
            onClick = access.openAppInfo,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        ) { Text("Open app info") }
    }
}
