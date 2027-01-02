package dev.tether.app

import android.Manifest
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Intent
import android.graphics.drawable.Icon
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.delay

private const val LOOK_AGAIN_MS = 500L
private const val CHOSEN = "chosen"

data class SoundPlace(val pcId: String?, val name: String, val problem: String?, val playing: Boolean)

class SoundActivity : ComponentActivity() {
    private val app get() = application as TetherApp
    private var chosen: String? = null
    private var asking by mutableStateOf(false)

    private val permission =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            val pcId = chosen
            if (granted && pcId != null) {
                playOn(pcId)
            } else {
                finishWith("Tether needs permission to record audio to send the phone's sound. It never uses the microphone.")
            }
        }

    private val capture =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val approval = result.data
            val pcId = chosen
            if (result.resultCode == RESULT_OK && approval != null && pcId != null) {
                SoundShareService.start(this, result.resultCode, approval, pcId)
            }
            finish()
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        chosen = savedInstanceState?.getString(CHOSEN)
        asking = chosen != null
        if (app.links.store.load().getOrNull().isNullOrEmpty()) {
            finishWith("Pair a PC in Tether first.")
            return
        }
        LinkService.refresh(this)
        setContent { TetherTheme { if (!asking) Choice() } }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(CHOSEN, chosen)
    }

    @Composable
    private fun Choice() {
        val places by produceState(app.links.soundPlaces()) {
            while (true) {
                delay(LOOK_AGAIN_MS)
                value = app.links.soundPlaces()
            }
        }
        AlertDialog(
            onDismissRequest = ::finish,
            properties = DialogProperties(securePolicy = OwnScreens.dialogPolicy),
            containerColor = MaterialTheme.colorScheme.background,
            title = { Text("Play sound on", fontWeight = FontWeight.Bold) },
            text = {
                Column(
                    Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    for (place in places) {
                        val mark = if (place.playing) "✓ " else ""
                        val problem = place.problem?.let { " ($it)" }.orEmpty()
                        SecondaryButton(
                            mark + place.name + problem,
                            enabled = place.playing || place.problem == null,
                        ) { choose(place) }
                    }
                    if (places.none { it.pcId != null && it.playing }) {
                        Text(
                            "For a PC, Android asks to share your screen. Tether sends only the sound.",
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            },
            confirmButton = {
                if (Build.VERSION.SDK_INT >= 33 && !app.choices.soundTileAdded) {
                    TextButton(onClick = ::addTile) {
                        Text("Add to Quick Settings", color = MaterialTheme.colorScheme.onBackground)
                    }
                }
            },
            dismissButton = {
                TextButton(onClick = ::finish) {
                    Text("Cancel", color = MaterialTheme.colorScheme.onBackground)
                }
            },
        )
    }

    private fun choose(place: SoundPlace) {
        when {
            place.playing -> finish()
            place.pcId == null -> {
                app.links.playSoundHere()
                finish()
            }

            hasSoundAccess(this) -> playOn(place.pcId)
            else -> {
                chosen = place.pcId
                asking = true
                permission.launch(Manifest.permission.RECORD_AUDIO)
            }
        }
    }

    private fun playOn(pcId: String) {
        if (ScreenShareService.active) {
            app.choices.shareSound = true
            LinkService.refresh(this)
            finish()
            return
        }
        if (SoundShareService.moveTo(pcId)) {
            finish()
            return
        }
        chosen = pcId
        asking = true
        val manager = getSystemService(MediaProjectionManager::class.java)
        val request = if (Build.VERSION.SDK_INT >= 34) {
            manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
        } else {
            manager.createScreenCaptureIntent()
        }
        runCatching { capture.launch(request) }
            .onFailure { finishWith("This phone cannot send its sound.") }
    }

    @RequiresApi(33)
    private fun addTile() {
        getSystemService(StatusBarManager::class.java).requestAddTileService(
            ComponentName(this, SoundTile::class.java),
            getString(R.string.sound_tile),
            Icon.createWithResource(this, R.drawable.sound),
            mainExecutor,
        ) { result ->
            app.choices.soundTileAdded = result == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED ||
                result == StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED
            if (app.choices.soundTileAdded) finish()
        }
    }

    private fun finishWith(message: String) {
        Toast.makeText(applicationContext, message, Toast.LENGTH_LONG).show()
        finish()
    }
}
