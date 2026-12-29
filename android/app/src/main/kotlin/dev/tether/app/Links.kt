package dev.tether.app

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.OkHttpClient
import uniffi.tether_core.CallEntry
import uniffi.tether_core.DndState
import uniffi.tether_core.FindState
import uniffi.tether_core.Notification
import uniffi.tether_core.PhoneChannel
import java.util.concurrent.Callable
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class Links(context: Context) {
    val store = PairingStore(context)
    internal var notificationForwarder: NotificationForwarder? = null
    private val main = context.mainExecutor
    val statuses = MutableStateFlow<Map<String, Status>>(emptyMap())

    private val http = OkHttpClient.Builder().pingInterval(20, TimeUnit.SECONDS).build()
    private val executor = Executors.newSingleThreadScheduledExecutor()
    private val clients = mutableMapOf<String, Pair<PhoneChannel, LinkClient>>()
    private var calls: List<CallEntry> = emptyList()
    private var colors: List<UInt>? = null
    private var ringAllowed = false
    private var locationAllowed = false
    private val ringer = Ringer(context) { shareFind() }
    private val locator = Locator(context)
    private val dnd = DndController(context) { shareDnd(it) }

    val ringing: Boolean get() = ringer.ringing

    fun dndState(): DndState = dnd.state()

    init {
        val connectivity = context.getSystemService(ConnectivityManager::class.java)
        connectivity.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    each { it.networkChanged() }
                }
            },
        )
    }

    @Synchronized
    fun sync(): Result<Boolean> {
        val pairings = store.load().getOrElse { return Result.failure(it) }.associateBy { it.id }
        for (id in clients.keys - pairings.keys) {
            clients.remove(id)?.second?.stop()
            statuses.update { it - id }
        }
        for ((id, pairing) in pairings - clients.keys) {
            val channel = runCatching {
                PhoneChannel(pairing.code, pairing.privateKey, pairing.publicKey)
            }.getOrNull() ?: continue
            val client = LinkClient(
                channel,
                http,
                executor,
                dismiss = { items ->
                    main.execute {
                        if (clients[id]?.first === channel) notificationForwarder?.dismiss(items)
                    }
                },
                readActiveNotifications = { reply ->
                    main.execute { reply(notificationForwarder?.activeForMirroring()) }
                },
                ring = { on ->
                    main.execute { if (on) ringer.start() else ringer.stop() }
                },
                locate = { reply -> main.execute { locator.locate(reply) } },
                dnd = { on -> main.execute { dnd.set(on) } },
            ) { status ->
                statuses.update { it + (id to status) }
            }
            clients[id] = channel to client
            if (calls.isNotEmpty()) client.setCalls(calls)
            colors?.let(client::setColors)
            client.setFind(find())
            client.setDnd(dnd.state())
            client.start()
        }
        return Result.success(pairings.isNotEmpty())
    }

    @Synchronized
    fun hasActiveClients(): Boolean = clients.isNotEmpty()

    @Synchronized
    fun stop() {
        clients.values.forEach { it.second.stop() }
        clients.clear()
        statuses.value = emptyMap()
        stopRinging()
    }

    fun stopRinging() = main.execute { ringer.stop() }

    @Synchronized
    fun allowFinding(ring: Boolean, location: Boolean) {
        ringAllowed = ring
        locationAllowed = location
        if (!ring) stopRinging()
        shareFind()
    }

    fun allowDnd(allow: Boolean) = dnd.setAllowed(allow)

    fun refreshDnd() = dnd.publish()

    @Synchronized
    private fun shareFind() {
        clients.values.forEach { it.second.setFind(find()) }
    }

    @Synchronized
    private fun shareDnd(state: DndState) {
        clients.values.forEach { it.second.setDnd(state) }
    }

    private fun find() = FindState(ringAllowed, ringer.ringing, locationAllowed)

    fun icon(app: String, png: ByteArray) = each { it.icon(app, png) }

    fun notify(notification: Notification) = each { it.notify(notification) }

    fun remove(key: String) = each { it.remove(key) }

    @Synchronized
    fun setCalls(calls: List<CallEntry>) {
        this.calls = calls
        clients.values.forEach { it.second.setCalls(calls) }
    }

    @Synchronized
    fun setColors(colors: List<UInt>) {
        this.colors = colors
        clients.values.forEach { it.second.setColors(colors) }
    }

    @Synchronized
    fun unacknowledged(): Int = executor.submit(
        Callable { clients.values.sumOf { it.first.unacknowledged().toInt() } },
    ).get()

    @Synchronized
    fun confirmed(ids: Set<String>): Int = executor.submit(
        Callable { ids.count { clients[it]?.first?.unacknowledged() == 0u } },
    ).get()

    @Synchronized
    private fun each(action: (LinkClient) -> Unit) {
        clients.values.forEach { action(it.second) }
    }
}
