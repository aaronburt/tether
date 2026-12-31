package dev.tether.app

import android.Manifest
import android.annotation.SuppressLint
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.telecom.TelecomManager
import android.telephony.TelephonyManager
import uniffi.tether_core.CallState
import uniffi.tether_core.IncomingCall
import kotlin.random.Random

fun hasCallControlAccess(context: Context): Boolean =
    listOf(Manifest.permission.READ_PHONE_STATE, Manifest.permission.ANSWER_PHONE_CALLS)
        .all { context.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }

class CallController(
    private val context: Context,
    private val canSilence: () -> Boolean,
    private val silenceRinger: (Boolean) -> Boolean,
    private val appCall: () -> AppCall?,
    private val changed: (CallState) -> Unit,
) {
    private val handler = Handler(Looper.getMainLooper())
    private val announce = Runnable { changed(state()) }
    private var receiver: BroadcastReceiver? = null
    private var incoming: IncomingCall? = null
    private var phoneState = TelephonyManager.EXTRA_STATE_IDLE
    private var lastId = Random.nextInt(1, Int.MAX_VALUE / 2).toUInt()

    fun state(): CallState = CallState(available = receiver != null, incoming = incoming)

    fun setAllowed(allow: Boolean) {
        if (allow && hasCallControlAccess(context)) watch() else stop()
        changed(state())
    }

    @SuppressLint("MissingPermission")
    fun decline(call: UInt) {
        val ringing = incoming ?: return
        if (ringing.call != call || !ringing.canDecline) return
        if (!hasCallControlAccess(context) || !stillRinging()) return
        @Suppress("DEPRECATION")
        context.getSystemService(TelecomManager::class.java).endCall()
    }

    fun silence(call: UInt) {
        val ringing = incoming ?: return
        if (ringing.call != call || ringing.silenced || !silenceRinger(true)) return
        incoming = ringing.copy(silenced = true)
        changed(state())
    }

    fun appCallShown() {
        val ringing = incoming ?: return
        val named = withAppCall(ringing)
        if (named == ringing) return
        incoming = named
        handler.removeCallbacks(announce)
        announce.run()
    }

    private fun withAppCall(ringing: IncomingCall): IncomingCall {
        if (ringing.number.isNotEmpty()) return ringing
        val call = appCall() ?: return ringing
        return ringing.copy(name = call.caller, canDecline = false)
    }

    private fun watch() {
        if (receiver != null) return
        phoneState = currentState()
        val watcher = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                val next = intent?.getStringExtra(TelephonyManager.EXTRA_STATE) ?: return
                @Suppress("DEPRECATION")
                val number = intent.getStringExtra(TelephonyManager.EXTRA_INCOMING_NUMBER)
                heard(next, number.orEmpty())
            }
        }
        val filter = IntentFilter(TelephonyManager.ACTION_PHONE_STATE_CHANGED)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            context.registerReceiver(watcher, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            context.registerReceiver(watcher, filter)
        }
        receiver = watcher
    }

    private fun stop() {
        receiver?.let { runCatching { context.unregisterReceiver(it) } }
        receiver = null
        forget()
    }

    private fun heard(next: String, number: String) {
        val previous = phoneState
        phoneState = next
        if (next != TelephonyManager.EXTRA_STATE_RINGING) {
            if (incoming == null) return
            forget()
            changed(state())
            return
        }
        val known = incoming
        val updated = when {
            known == null -> {
                lastId += 1u
                withAppCall(
                    IncomingCall(
                        call = lastId,
                        number = number,
                        name = nameOf(number),
                        canDecline = previous == TelephonyManager.EXTRA_STATE_IDLE,
                        canSilence = canSilence(),
                        silenced = false,
                    ),
                )
            }

            known.number.isEmpty() && number.isNotEmpty() ->
                known.copy(number = number, name = nameOf(number))

            else -> return
        }
        incoming = updated
        handler.removeCallbacks(announce)
        if (updated.number.isEmpty() && updated.name.isEmpty()) {
            handler.postDelayed(announce, CALLER_WAIT_MS)
        } else {
            announce.run()
        }
    }

    private fun forget() {
        handler.removeCallbacks(announce)
        if (incoming?.silenced == true) silenceRinger(false)
        incoming = null
    }

    private fun nameOf(number: String): String {
        val allowed = context.checkSelfPermission(Manifest.permission.READ_CONTACTS) ==
            PackageManager.PERMISSION_GRANTED
        return if (allowed && number.isNotBlank()) lookupName(context, number) else ""
    }

    @SuppressLint("MissingPermission")
    @Suppress("DEPRECATION")
    private fun currentState(): String =
        when (context.getSystemService(TelephonyManager::class.java).callState) {
            TelephonyManager.CALL_STATE_RINGING -> TelephonyManager.EXTRA_STATE_RINGING
            TelephonyManager.CALL_STATE_OFFHOOK -> TelephonyManager.EXTRA_STATE_OFFHOOK
            else -> TelephonyManager.EXTRA_STATE_IDLE
        }

    private fun stillRinging() = currentState() == TelephonyManager.EXTRA_STATE_RINGING

    private companion object {
        const val CALLER_WAIT_MS = 1_500L
    }
}
