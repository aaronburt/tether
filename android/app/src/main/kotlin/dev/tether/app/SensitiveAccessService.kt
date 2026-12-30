package dev.tether.app

import kotlin.system.exitProcess

class SensitiveAccessService : ISensitiveAccess.Stub() {
    override fun destroy() {
        exitProcess(0)
    }

    override fun setAllowed(allowed: Boolean): Boolean =
        ProcessBuilder(SensitiveAccess.command(allowed)).start().waitFor() == 0
}
