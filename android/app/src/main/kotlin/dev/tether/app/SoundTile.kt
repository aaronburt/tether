package dev.tether.app

import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

class SoundTile : TileService() {
    private val app get() = application as TetherApp

    override fun onTileAdded() {
        app.choices.soundTileAdded = true
    }

    override fun onTileRemoved() {
        app.choices.soundTileAdded = false
    }

    override fun onStartListening() {
        app.choices.soundTileAdded = true
        showing = this
        show()
    }

    override fun onStopListening() {
        if (showing === this) showing = null
    }

    override fun onClick() {
        if (isLocked) unlockAndRun(::choose) else choose()
    }

    private fun show() {
        val tile = qsTile ?: return
        val playingOn = app.links.soundPlaysOn()
        tile.state = if (playingOn == null) Tile.STATE_INACTIVE else Tile.STATE_ACTIVE
        tile.subtitle = playingOn?.let(app.links::nameOf) ?: "This phone"
        tile.updateTile()
    }

    @SuppressLint("StartActivityAndCollapseDeprecated")
    private fun choose() {
        val intent = Intent(this, SoundActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(
                PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE),
            )
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }

    companion object {
        @Volatile
        private var showing: SoundTile? = null

        fun refresh() {
            showing?.run { mainExecutor.execute(::show) }
        }
    }
}
