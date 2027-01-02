package dev.tether.app

import android.content.Context
import kotlin.system.exitProcess

class ClipboardAccessService(context: Context) : IClipboardAccess.Stub() {
    private val clipboard = ShellClipboard(context)

    override fun destroy() {
        exitProcess(0)
    }

    override fun watch(listener: IClipboardListener) =
        clipboard.watch { text -> runCatching { listener.copied(text) } }
}
