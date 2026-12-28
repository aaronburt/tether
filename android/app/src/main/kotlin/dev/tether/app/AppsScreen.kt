package dev.tether.app

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private data class Installed(val name: String, val label: String, val icon: ImageBitmap)

@Composable
fun AppsScreen(app: TetherApp, back: () -> Unit) {
    val context = LocalContext.current
    val extras = LocalExtras.current
    var all by remember { mutableStateOf(app.choices.allApps) }
    var chosen by remember { mutableStateOf(app.choices.chosen) }
    val installed by produceState<List<Installed>?>(null) {
        value = withContext(Dispatchers.IO) {
            val manager = context.packageManager
            val launchable = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            manager.queryIntentActivities(launchable, 0)
                .distinctBy { it.activityInfo.packageName }
                .filter { it.activityInfo.packageName != context.packageName }
                .map {
                    Installed(
                        it.activityInfo.packageName,
                        it.loadLabel(manager).toString(),
                        picture(it.loadIcon(manager)),
                    )
                }
                .sortedBy { it.label.lowercase() }
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(
            Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            IconButton(onClick = back, Modifier.semantics { contentDescription = "Back" }) {
                Text("←", fontSize = 24.sp)
            }
            Text("Apps to mirror", fontSize = 22.sp, fontWeight = FontWeight.Bold)
        }
        LazyColumn(
            Modifier.navigationBarsPadding(),
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 24.dp),
        ) {
            item {
                Surface(color = extras.deck, contentColor = extras.onDeck, shape = Corner) {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .toggleable(all, role = Role.Switch) {
                                all = it
                                app.choices.allApps = it
                            }
                            .padding(horizontal = 20.dp, vertical = 18.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text("All apps", fontWeight = FontWeight.Bold, fontSize = 17.sp)
                            Text(
                                "Everything except Tether, including apps you install later",
                                color = extras.dim,
                                fontSize = 13.sp,
                            )
                        }
                        Switch(
                            checked = all,
                            onCheckedChange = null,
                            colors = SwitchDefaults.colors(
                                checkedTrackColor = Brand,
                                checkedThumbColor = extras.deck,
                            ),
                        )
                    }
                }
            }
            val list = installed
            if (list == null) {
                item {
                    Text(
                        "Loading your apps",
                        Modifier.padding(vertical = 16.dp),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            } else {
                items(list, key = { it.name }) { item ->
                    val on = all || item.name in chosen
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .toggleable(on, enabled = !all, role = Role.Switch) {
                                chosen = if (it) chosen + item.name else chosen - item.name
                                app.choices.chosen = chosen
                            }
                            .heightIn(min = 64.dp)
                            .padding(horizontal = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        Image(item.icon, contentDescription = null, Modifier.size(40.dp))
                        Text(item.label, Modifier.weight(1f), fontSize = 16.sp)
                        Switch(checked = on, onCheckedChange = null, enabled = !all)
                    }
                    HorizontalDivider()
                }
            }
        }
    }
}

private fun picture(drawable: Drawable): ImageBitmap {
    val bitmap = Bitmap.createBitmap(120, 120, Bitmap.Config.ARGB_8888)
    drawable.setBounds(0, 0, 120, 120)
    drawable.draw(Canvas(bitmap))
    return bitmap.asImageBitmap()
}
