package dev.tether.app

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.OkHttpClient
import uniffi.tether_core.CallAction
import uniffi.tether_core.CallEntry
import uniffi.tether_core.CallState
import uniffi.tether_core.ClipboardState
import uniffi.tether_core.DndState
import uniffi.tether_core.FindState
import uniffi.tether_core.Notification
import uniffi.tether_core.PhoneChannel
import uniffi.tether_core.PhoneNetwork
import uniffi.tether_core.ReplyResult
import uniffi.tether_core.ScreenControl
import uniffi.tether_core.ScreenState
import uniffi.tether_core.ScreenStatus
import java.util.concurrent.Callable
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class Links(context: Context) {
    private val appContext = context.applicationContext
    val store = PairingStore(context)
    internal var notificationForwarder: NotificationForwarder? = null
    private val main = context.mainExecutor
    val statuses = MutableStateFlow<Map<String, Status>>(emptyMap())
    private val choices = Choices(appContext)
    val announcedNames = MutableStateFlow(choices.announcedNames)

    private val http = OkHttpClient.Builder().pingInterval(20, TimeUnit.SECONDS).build()
    private val executor = Executors.newSingleThreadScheduledExecutor()
    private val clients = mutableMapOf<String, Pair<PhoneChannel, LinkClient>>()
    private var calls: List<CallEntry> = emptyList()
    private var colors: List<UInt>? = null
    private var repliesAllowed = false
    private var ringAllowed = false
    private var locationAllowed = false
    private var textAllowed = false
    private var filesAllowed = false
    private var clipboardReceived = false
    private val fileWorker = Executors.newSingleThreadExecutor()
    private var photosAllowed = false
    private val photos = PhotoLibrary(appContext, choices)
    private var screenAllowed = false
    private var screenControlAllowed = false
    private var soundAllowed = false
    private var screenStatus = ScreenStatus.IDLE
    private var screenWidth = 0
    private var screenHeight = 0
    private var activeScreenPcId: String? = null
    internal val phoneStatus = PhoneStatusMonitor(appContext) { status ->
        each { it.setPhoneStatus(status) }
    }
    private val quietPhone = (appContext as TetherApp).quietPhone
    internal val media = MediaMonitor(
        appContext,
        choices,
        quietPhone,
        changed = { state -> each { it.setMedia(state) } },
        volumeChanged = { volume -> each { it.setMediaVolume(volume) } },
        progressChanged = { progress -> each { it.setMediaProgress(progress) } },
        coverChanged = { session, cover -> each { it.setMediaCover(session, cover) } },
    )
    val clipboard = ClipboardSource(
        appContext,
        copied = { shareCopied(it) },
        changed = { shareClipboardState() },
    )
    private val ringer = Ringer(context) { shareFind() }
    private val locator = Locator(context)
    private val dnd = DndController(context) { shareDnd(it) }

    private val calling = CallController(
        appContext,
        canSilence = { notificationForwarder != null },
        silenceRinger = { on -> notificationForwarder?.silenceCalls(on) == true },
        appCall = { notificationForwarder?.ringingAppCall() },
    ) { shareCall(it) }

    val ringing: Boolean get() = ringer.ringing

    fun dndState(): DndState = dnd.state()

    fun callState(): CallState = calling.state()

    fun appCallShown() = calling.appCallShown()

    init {
        quietPhone.changed = { main.execute(media::quietChanged) }
        val connectivity = context.getSystemService(ConnectivityManager::class.java)
        connectivity.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                private var active: Network? = null

                override fun onAvailable(network: Network) {
                    active = network
                    reconnect()
                }

                override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
                    if (network != active) return
                    val type = phoneNetwork(capabilities)
                    main.execute { phoneStatus.networkChanged(type) }
                }

                override fun onLost(network: Network) {
                    if (network != active) return
                    active = null
                    main.execute { phoneStatus.networkChanged(PhoneNetwork.UNKNOWN) }
                }
            },
        )
        fileWorker.execute { clearUnfinishedFiles(appContext) }
        ScreenControlService.onAvailabilityChanged = {
            main.execute { shareScreen() }
        }
    }

    @Synchronized
    fun sync(): Result<Boolean> {
        val pairings = store.load().getOrElse { return Result.failure(it) }.associateBy { it.id }
        for (id in clients.keys - pairings.keys) {
            if (id == activeScreenPcId) {
                ScreenShareService.stop(appContext)
                clearScreenSession()
            }
            if (id == SoundShareService.pcId) SoundShareService.stop()
            clients.remove(id)?.second?.stop()
            statuses.update { it - id }
        }
        for ((id, pairing) in pairings - clients.keys) {
            val channel = runCatching {
                PhoneChannel(pairing.code, pairing.privateKey, pairing.publicKey)
            }.getOrNull() ?: continue
            channel.offerTyping(typingSupported)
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
                reply = { key, time, text, answer ->
                    main.execute {
                        val result = if (clients[id]?.first === channel && choices.allowReply) {
                            notificationForwarder?.reply(key, time, text) ?: ReplyResult.FAILED
                        } else {
                            ReplyResult.OFF
                        }
                        answer(result)
                    }
                },
                ring = { on ->
                    main.execute { if (on) ringer.start() else ringer.stop() }
                },
                locate = { reply -> main.execute { locator.locate(reply) } },
                dnd = { on -> main.execute { dnd.set(on) } },
                mediaControl = { session, action ->
                    main.execute {
                        if (clients[id]?.first === channel && statuses.value[id] == Status.Connected) {
                            media.control(session, action)
                        }
                    }
                },
                setVolume = { session, level ->
                    main.execute {
                        if (clients[id]?.first === channel && statuses.value[id] == Status.Connected) {
                            media.setVolume(session, level)
                        }
                    }
                },
                seek = { session, position ->
                    main.execute {
                        if (clients[id]?.first === channel && statuses.value[id] == Status.Connected) {
                            media.seek(session, position)
                        }
                    }
                },
                callControl = { call, action ->
                    main.execute {
                        if (clients[id]?.first === channel && statuses.value[id] == Status.Connected) {
                            when (action) {
                                CallAction.DECLINE -> calling.decline(call)
                                CallAction.SILENCE -> calling.silence(call)
                            }
                        }
                    }
                },
                screenStart = { main.execute { onScreenStart(id) } },
                screenStop = { main.execute { onScreenStop(id) } },
                screenControl = { control -> main.execute { onScreenControl(id, control) } },
                screenSeen = { frame -> ScreenShareService.seen(id, frame) },
                screenRefresh = { ScreenShareService.refresh(id) },
                showText = { text, reply ->
                    main.execute {
                        val current = clients[id]?.first === channel && choices.receiveText
                        reply(current && showSharedText(appContext, pcLabel(choices, pairing), text))
                    }
                },
                named = { name ->
                    main.execute {
                        choices.setAnnouncedName(id, name)
                        announcedNames.value = choices.announcedNames
                    }
                },
                recentPhotos = photos::recent,
                readPhoto = photos::read,
                files = PcFiles(
                    appContext,
                    fileWorker,
                    FileNotices(appContext, id) { pcLabel(choices, pairing) },
                ),
                copied = { text ->
                    main.execute {
                        if (clients[id]?.first === channel && choices.receiveClipboard) {
                            copyFromPc(appContext, text)
                        }
                    }
                },
            ) { status ->
                statuses.update { it + (id to status) }
                SoundShareService.linkChanged(id, status == Status.Connected)
                if (status != Status.Connected) {
                    main.execute { onScreenPeerDisconnected(id) }
                }
            }
            clients[id] = channel to client
            client.allowReplies(repliesAllowed)
            if (calls.isNotEmpty()) client.setCalls(calls)
            colors?.let(client::setColors)
            phoneStatus.current?.let(client::setPhoneStatus)
            client.setFind(find())
            client.setDnd(dnd.state())
            client.setTextReceive(textAllowed)
            client.allowFiles(filesAllowed)
            client.setClipboard(clipboardState())
            client.setCall(calling.state())
            media.current?.let(client::setMedia)
            media.volume?.let(client::setMediaVolume)
            media.progress()?.let(client::setMediaProgress)
            media.current?.let { client.setMediaCover(it.session, media.cover) }
            client.setScreen(screenStateFor(id))
            client.allowSound(soundAllowed)
            client.setPhotos(photosAllowed)
            client.start()
        }
        return Result.success(pairings.isNotEmpty())
    }

    @Synchronized
    fun hasActiveClients(): Boolean = clients.isNotEmpty()

    @Synchronized
    fun stop() {
        ScreenShareService.stop(appContext)
        SoundShareService.stop()
        clearScreenSession()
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

    @Synchronized
    fun allowText(allow: Boolean) {
        textAllowed = allow
        clients.values.forEach { it.second.setTextReceive(allow) }
    }

    @Synchronized
    fun shareText(pcId: String, text: String, delivered: (Boolean) -> Unit) {
        val client = clients[pcId]?.second
        if (client == null) {
            delivered(false)
            return
        }
        client.shareText(text) { sent -> main.execute { delivered(sent) } }
    }

    @Synchronized
    fun allowFiles(allow: Boolean) {
        filesAllowed = allow
        clients.values.forEach { it.second.allowFiles(allow) }
    }

    @Synchronized
    fun allowClipboard(share: Boolean, receive: Boolean) {
        clipboardReceived = receive
        clipboard.allow(share)
        shareClipboardState()
    }

    @Synchronized
    private fun shareCopied(text: String) {
        clients.values.forEach { it.second.shareClipboard(text) }
    }

    private fun clipboardState() =
        ClipboardState(send = clipboard.running.value, `receive` = clipboardReceived)

    @Synchronized
    private fun shareClipboardState() {
        clients.values.forEach { it.second.setClipboard(clipboardState()) }
    }

    @Synchronized
    fun sendFiles(pcId: String, sources: List<OutgoingFile>, started: (Boolean) -> Unit) {
        val client = clients[pcId]?.second
        if (client == null) {
            sources.forEach(OutgoingFile::close)
            started(false)
            return
        }
        client.sendFiles(sources) { taken -> main.execute { started(taken) } }
    }

    @Synchronized
    fun cancelFile(pcId: String, transfer: String) {
        clients[pcId]?.second?.cancelFile(transfer)
    }

    @Synchronized
    fun allowPhotos(allow: Boolean) {
        photosAllowed = allow
        clients.values.forEach { it.second.setPhotos(allow) }
        if (allow) photos.watch { each { it.photosChanged() } } else photos.unwatch()
    }

    @Synchronized
    fun allowReplies(allow: Boolean) {
        repliesAllowed = allow
        clients.values.forEach { it.second.allowReplies(allow) }
    }

    fun replyable(key: String, time: Long, replyable: Boolean) =
        each { it.replyable(key, time, replyable) }

    fun allowDnd(allow: Boolean) = dnd.setAllowed(allow)

    fun refreshDnd() = dnd.publish()

    fun allowCallControl(allow: Boolean) = calling.setAllowed(allow)

    fun refreshMedia() {
        if (choices.allowMedia && notificationForwarder != null && hasActiveClients()) {
            media.start()
        } else {
            media.stop()
        }
    }

    @Synchronized
    fun allowScreen(share: Boolean, control: Boolean) {
        screenAllowed = share
        screenControlAllowed = control
        if (!share) {
            ScreenShareService.stop(appContext)
            clearScreenSession()
        }
        shareScreen()
    }

    @Synchronized
    private fun onScreenStart(pcId: String) {
        if (!screenAllowed) {
            clients[pcId]?.second?.setScreen(screenStateFor(pcId))
            return
        }
        if (activeScreenPcId != null && activeScreenPcId != pcId) {
            clients[pcId]?.second?.setScreen(
                ScreenState(
                    allowed = true,
                    status = ScreenStatus.UNAVAILABLE,
                    canControl = false,
                    width = 0u,
                    height = 0u,
                ),
            )
            return
        }
        activeScreenPcId = pcId
        screenStatus = ScreenStatus.WAITING_APPROVAL
        screenWidth = 0
        screenHeight = 0
        shareScreen()
        ScreenShareService.showRequestNotification(appContext, pcId)
    }

    @Synchronized
    private fun onScreenStop(pcId: String) {
        if (activeScreenPcId != pcId) return
        ScreenShareService.stop(appContext)
        clearScreenSession()
        shareScreen()
    }

    @Synchronized
    private fun onScreenPeerDisconnected(pcId: String) {
        if (activeScreenPcId != pcId) return
        ScreenShareService.stop(appContext)
        clearScreenSession()
        shareScreen()
    }

    @Synchronized
    private fun onScreenControl(pcId: String, control: ScreenControl) {
        if (pcId != activeScreenPcId || !canControlNow()) return
        ScreenControlService.instance?.perform(control)
    }

    @Synchronized
    fun screenLive(pcId: String?, width: Int, height: Int) {
        val target = pcId ?: activeScreenPcId
        if (!screenAllowed || target == null || statuses.value[target] != Status.Connected) {
            ScreenShareService.stop(appContext)
            clearScreenSession()
            shareScreen()
            return
        }
        activeScreenPcId = target
        screenStatus = ScreenStatus.LIVE
        screenWidth = width
        screenHeight = height
        shareScreen()
    }

    @Synchronized
    fun screenDenied(pcId: String?) = screenStopped(pcId, ScreenStatus.DENIED)

    @Synchronized
    fun screenStopped(pcId: String?, status: ScreenStatus) {
        if (pcId != null && activeScreenPcId != null && pcId != activeScreenPcId) return
        val target = pcId ?: activeScreenPcId
        clearScreenSession()
        val reportDenied = target != null && status == ScreenStatus.DENIED && screenAllowed
        if (reportDenied) {
            clients[target]?.second?.setScreen(
                ScreenState(
                    allowed = true,
                    status = ScreenStatus.DENIED,
                    canControl = false,
                    width = 0u,
                    height = 0u,
                ),
            )
        }
        clients.forEach { (id, pair) ->
            if (!reportDenied || id != target) {
                pair.second.setScreen(screenStateFor(id))
            }
        }
    }

    @Synchronized
    fun sendScreenFrame(
        pcId: String?,
        frameId: UInt,
        width: UShort,
        height: UShort,
        jpeg: ByteArray,
    ): Boolean {
        val target = pcId ?: activeScreenPcId ?: return false
        if (!screenAllowed || screenStatus != ScreenStatus.LIVE || target != activeScreenPcId) {
            return false
        }
        val client = clients[target]?.second ?: return false
        return client.sendScreenFrame(frameId, width, height, jpeg)
    }

    @Synchronized
    fun screenPlaysVideo(pcId: String?): Boolean =
        clients[pcId ?: activeScreenPcId]?.second?.playsVideo() == true

    @Synchronized
    fun sendScreenVideo(pcId: String?, picture: VideoPicture): Boolean {
        val target = pcId ?: activeScreenPcId ?: return false
        if (!screenAllowed || screenStatus != ScreenStatus.LIVE || target != activeScreenPcId) {
            return false
        }
        return clients[target]?.second?.sendScreenVideo(picture) == true
    }

    @Synchronized
    fun allowSound(allow: Boolean) {
        if (soundAllowed == allow) return
        soundAllowed = allow
        clients.values.forEach { it.second.allowSound(allow) }
        ScreenShareService.soundChanged()
    }

    @Synchronized
    fun screenPlaysSound(pcId: String?): Boolean =
        soundAllowed && clients[pcId ?: activeScreenPcId]?.second?.playsSound() == true

    @Synchronized
    fun sendSound(pcId: String?, packets: List<ByteArray>) {
        val target = pcId ?: activeScreenPcId
        val live = screenAllowed && screenStatus == ScreenStatus.LIVE && target == activeScreenPcId
        if (live && soundAllowed) clients[target]?.second?.sendSound(packets)
    }

    @Synchronized
    fun playSound(pcId: String, playing: Boolean) {
        clients[pcId]?.second?.playSound(playing)
    }

    @Synchronized
    fun sendPhoneSound(pcId: String, packets: List<ByteArray>) {
        clients[pcId]?.second?.sendSound(packets)
    }

    fun soundPlaysOn(): String? =
        SoundShareService.pcId ?: ScreenShareService.activePcId?.takeIf(::screenPlaysSound)

    fun playSoundHere() {
        SoundShareService.stop()
        if (ScreenShareService.active) {
            choices.shareSound = false
            LinkService.refresh(appContext)
        }
    }

    @Synchronized
    private fun canHear(pcId: String): Boolean {
        val client = clients[pcId]?.second ?: return false
        return if (ScreenShareService.active) {
            pcId == ScreenShareService.activePcId && client.playsSound()
        } else {
            client.hearsPhone()
        }
    }

    fun soundPlaces(): List<SoundPlace> {
        val playingOn = soundPlaysOn()
        val pcs = store.load().getOrNull().orEmpty().map { pairing ->
            val problem = when {
                statuses.value[pairing.id] != Status.Connected -> "not connected"
                ScreenShareService.active && pairing.id != ScreenShareService.activePcId ->
                    "another PC shows your screen"

                !canHear(pairing.id) -> "can't play sound"
                else -> null
            }
            SoundPlace(pairing.id, pcLabel(choices, pairing), problem, pairing.id == playingOn)
        }
        return listOf(SoundPlace(null, "This phone", null, playingOn == null)) + pcs
    }

    fun nameOf(pcId: String): String =
        store.load().getOrNull()?.find { it.id == pcId }?.let { pcLabel(choices, it) } ?: "your PC"

    private fun clearScreenSession() {
        activeScreenPcId = null
        screenStatus = ScreenStatus.IDLE
        screenWidth = 0
        screenHeight = 0
    }

    private fun canControlNow(): Boolean =
        screenAllowed &&
            screenStatus == ScreenStatus.LIVE &&
            screenControlAllowed &&
            ScreenControlService.isActive(appContext)

    private fun screenStateFor(pcId: String): ScreenState {
        if (!screenAllowed) {
            return ScreenState(
                allowed = false,
                status = ScreenStatus.IDLE,
                canControl = false,
                width = 0u,
                height = 0u,
            )
        }
        if (activeScreenPcId == null) {
            return ScreenState(
                allowed = true,
                status = ScreenStatus.IDLE,
                canControl = false,
                width = 0u,
                height = 0u,
            )
        }
        if (pcId != activeScreenPcId) {
            return ScreenState(
                allowed = true,
                status = ScreenStatus.UNAVAILABLE,
                canControl = false,
                width = 0u,
                height = 0u,
            )
        }
        val live = screenStatus == ScreenStatus.LIVE && screenWidth >= 2 && screenHeight >= 2
        return ScreenState(
            allowed = true,
            status = screenStatus,
            canControl = live && canControlNow(),
            width = if (live) screenWidth.toUShort() else 0u,
            height = if (live) screenHeight.toUShort() else 0u,
        )
    }

    @Synchronized
    private fun shareScreen() {
        clients.forEach { (id, pair) -> pair.second.setScreen(screenStateFor(id)) }
    }

    @Synchronized
    private fun shareFind() {
        clients.values.forEach { it.second.setFind(find()) }
    }

    @Synchronized
    private fun shareDnd(state: DndState) {
        clients.values.forEach { it.second.setDnd(state) }
    }

    @Synchronized
    private fun shareCall(state: CallState) {
        clients.values.forEach { it.second.setCall(state) }
    }

    private fun find() = FindState(ringAllowed, ringer.ringing, locationAllowed)

    internal fun reconnect() = each { it.networkChanged() }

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
