package dev.tether.app

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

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
            SensitiveRow(app, resumed)
        }
    }
}
