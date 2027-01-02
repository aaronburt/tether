package dev.tether.app

import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import okio.ByteString.Companion.toByteString
import uniffi.tether_core.CallAction
import uniffi.tether_core.CallEntry
import uniffi.tether_core.CallState
import uniffi.tether_core.ClipboardState
import uniffi.tether_core.DndState
import uniffi.tether_core.FileResult
import uniffi.tether_core.FindState
import uniffi.tether_core.LinkState
import uniffi.tether_core.LocationFix
import uniffi.tether_core.MediaAction
import uniffi.tether_core.MediaState
import uniffi.tether_core.MediaVolume
import uniffi.tether_core.Notification
import uniffi.tether_core.PhoneChannel
import uniffi.tether_core.Photo
import uniffi.tether_core.PhoneStatus
import uniffi.tether_core.ReplyResult
import uniffi.tether_core.ScreenControl
import uniffi.tether_core.ScreenState
import uniffi.tether_core.Step
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

enum class Status {
    Connecting,
    WaitingForDesktop,
    Connected,
    Refused,
}

class LinkClient(
    private val channel: PhoneChannel,
    private val http: OkHttpClient,
    private val executor: ScheduledExecutorService,
    private val dismiss: (List<uniffi.tether_core.NotificationRef>) -> Unit = {},
    private val readActiveNotifications: ((List<Notification>?) -> Unit) -> Unit = { reply -> reply(null) },
    private val reply: (String, Long, String, (ReplyResult) -> Unit) -> Unit =
        { _, _, _, answer -> answer(ReplyResult.GONE) },
    private val ring: (Boolean) -> Unit = {},
    private val locate: ((LocationFix?) -> Unit) -> Unit = { reply -> reply(null) },
    private val dnd: (Boolean) -> Unit = {},
    private val mediaControl: (UInt, MediaAction) -> Unit = { _, _ -> },
    private val setVolume: (UInt, UInt) -> Unit = { _, _ -> },
    private val callControl: (UInt, CallAction) -> Unit = { _, _ -> },
    private val screenStart: () -> Unit = {},
    private val screenStop: () -> Unit = {},
    private val screenControl: (ScreenControl) -> Unit = {},
    private val screenSeen: (UInt) -> Unit = {},
    private val screenRefresh: () -> Unit = {},
    private val named: (String) -> Unit = {},
    private val showText: (String, (Boolean) -> Unit) -> Unit = { _, reply -> reply(false) },
    private val recentPhotos: ((List<Photo>?) -> Unit) -> Unit = { reply -> reply(null) },
    private val readPhoto: (ULong, (ByteArray?) -> Unit) -> Unit = { _, reply -> reply(null) },
    private val files: FileKeeper = NoFiles,
    private val copied: (String) -> Unit = {},
    private val changed: (Status) -> Unit,
) {
    @Volatile
    private var socket: WebSocket? = null
    private val attempts = mutableListOf<WebSocket>()
    private var retry: ScheduledFuture<*>? = null
    private var wait = FIRST_RETRY
    private var stopped = false
    private var lastText = 0uL
    private val awaitedTexts = mutableMapOf<ULong, (Boolean) -> Unit>()
    private var joined = false
    private var lastFile = 0uL
    private val outgoing = mutableMapOf<ULong, OutgoingFile>()
    private var incoming: String? = null
    private var fileCheck: ScheduledFuture<*>? = null

    fun start() = run { open() }

    fun stop() = run {
        stopped = true
        retry?.cancel(false)
        abandonAttempts()
        socket?.close(1000, null)
        socket = null
        joined = false
        failTexts()
        abandonFiles()
    }

    fun icon(app: String, png: ByteArray) = run { channel.setIcon(app, png) }

    fun notify(notification: Notification) = run { perform(channel.notify(notification)) }

    fun remove(key: String) = run { perform(channel.remove(key)) }

    fun allowReplies(allow: Boolean) = run { perform(channel.allowReplies(allow)) }

    fun replyable(key: String, time: Long, replyable: Boolean) =
        run { perform(channel.setReplyable(key, time, replyable)) }

    fun setCalls(calls: List<CallEntry>) = run { perform(channel.setCalls(calls)) }

    fun setColors(colors: List<UInt>) = run { perform(channel.setColors(colors)) }

    fun setPhoneStatus(status: PhoneStatus) = run { perform(channel.setPhoneStatus(status)) }

    fun setFind(find: FindState) = run { perform(channel.setFind(find)) }

    fun setDnd(state: DndState) = run { perform(channel.setDnd(state)) }

    fun setMedia(state: MediaState?) = run { perform(channel.setMedia(state)) }

    fun setMediaVolume(volume: MediaVolume?) = run { perform(channel.setMediaVolume(volume)) }

    fun setCall(state: CallState) = run { perform(channel.setCall(state)) }

    fun setScreen(state: ScreenState) = run { perform(channel.setScreen(state)) }

    fun setTextReceive(receive: Boolean) = run { perform(channel.setTextReceive(receive)) }

    fun setClipboard(state: ClipboardState) = run { perform(channel.setClipboard(state)) }

    fun shareClipboard(text: String) = run {
        if (socket != null) perform(channel.shareClipboard(text))
    }

    fun shareText(text: String, delivered: (Boolean) -> Unit) =
        run { attemptText(text, TEXT_ATTEMPTS, delivered) }

    private fun attemptText(text: String, attempts: Int, delivered: (Boolean) -> Unit) {
        val token = ++lastText
        val steps = if (stopped || socket == null) emptyList() else channel.shareText(token, text)
        if (steps.isNotEmpty()) {
            awaitedTexts[token] = delivered
            executor.schedule(
                { awaitedTexts.remove(token)?.invoke(false) },
                TEXT_TIMEOUT,
                TimeUnit.SECONDS,
            )
            perform(steps)
        } else if (attempts > 1 && !stopped) {
            executor.schedule(
                { attemptText(text, attempts - 1, delivered) },
                TEXT_RETRY_MILLIS,
                TimeUnit.MILLISECONDS,
            )
        } else {
            delivered(false)
        }
    }

    fun allowFiles(allow: Boolean) = run { performFiles(channel.allowFiles(allow)) }

    fun sendFiles(sources: List<OutgoingFile>, started: (Boolean) -> Unit) =
        run { attemptFiles(sources, FILE_ATTEMPTS, started) }

    private fun attemptFiles(sources: List<OutgoingFile>, attempts: Int, started: (Boolean) -> Unit) {
        if (joined && channel.takesFiles()) {
            started(true)
            for (source in sources) {
                val token = ++lastFile
                outgoing[token] = source
                performFiles(channel.sendFile(token, source.name, source.size.toULong()))
            }
            watchFiles()
        } else if (attempts > 1 && !stopped) {
            executor.schedule(
                { attemptFiles(sources, attempts - 1, started) },
                TEXT_RETRY_MILLIS,
                TimeUnit.MILLISECONDS,
            )
        } else {
            sources.forEach(OutgoingFile::close)
            started(false)
        }
    }

    fun cancelFile(key: String) = run {
        val token = key.toULongOrNull()?.takeIf { it in outgoing }
        performFiles(if (token != null) channel.cancelSending(token) else channel.cancelReceiving(key))
    }

    private fun performFiles(steps: List<Step>) {
        val (frames, rest) = steps.partition { it is Step.Send }
        perform(rest)
        if (joined) perform(frames)
    }

    private fun watchFiles() {
        if (fileCheck != null) return
        fileCheck = executor.scheduleWithFixedDelay(::checkFiles, FILE_CHECK, FILE_CHECK, TimeUnit.SECONDS)
    }

    private fun checkFiles() {
        if (joined) performFiles(channel.checkFiles())
        if (outgoing.isEmpty() && incoming == null) {
            fileCheck?.cancel(false)
            fileCheck = null
        }
    }

    private fun abandonFiles() {
        fileCheck?.cancel(false)
        fileCheck = null
        outgoing.forEach { (token, source) -> files.sent("$token", source, FileResult.CANCELLED) }
        outgoing.clear()
        incoming?.let { files.drop(it, FileResult.CANCELLED) }
        incoming = null
    }

    fun setPhotos(available: Boolean) = run { perform(channel.setPhotos(available)) }

    fun photosChanged() = run { perform(channel.photosChanged()) }

    fun sendScreenFrame(frameId: UInt, width: UShort, height: UShort, jpeg: ByteArray): Boolean {
        val activeSocket = socket ?: return false
        if (activeSocket.queueSize() > ScreenStream.MAX_WS_QUEUE_BYTES) return false
        run {
            val currentSocket = socket ?: return@run
            if (currentSocket.queueSize() > ScreenStream.MAX_WS_QUEUE_BYTES) return@run
            perform(channel.sendScreenFrame(frameId, width, height, jpeg))
        }
        return true
    }

    fun playsVideo(): Boolean = channel.desktopPlaysVideo()

    fun sendScreenVideo(picture: VideoPicture): Boolean {
        if (socket == null) return false
        run {
            perform(
                channel.sendScreenVideo(
                    picture.frame,
                    picture.width.toUShort(),
                    picture.height.toUShort(),
                    picture.key,
                    picture.data,
                ),
            )
        }
        return true
    }

    fun allowSound(allow: Boolean) = run { perform(channel.allowSound(allow)) }

    fun playsSound(): Boolean = channel.desktopPlaysSound()

    fun playSound(playing: Boolean) = run { perform(channel.playSound(playing)) }

    fun hearsPhone(): Boolean = channel.desktopHearsPhone()

    fun sendSound(packets: List<ByteArray>) = run {
        val waiting = socket?.queueSize() ?: return@run
        if (waiting <= ScreenStream.MAX_QUEUE_BEFORE_SOUND_BYTES) perform(channel.sendSound(packets))
    }

    fun networkChanged() = run {
        wait = FIRST_RETRY
        reconnect(0)
    }

    private fun run(task: () -> Unit) {
        executor.execute(task)
    }

    private fun open() {
        if (stopped) return
        changed(Status.Connecting)
        abandonAttempts()
        for (address in channel.addresses()) {
            val request = runCatching { Request.Builder().url(address).build() }
            request.onSuccess { attempts += http.newWebSocket(it, Listener()) }
        }
        if (attempts.isEmpty()) changed(Status.Refused)
    }

    private fun abandonAttempts() {
        attempts.forEach(WebSocket::cancel)
        attempts.clear()
    }

    private fun opened(webSocket: WebSocket) {
        if (!attempts.remove(webSocket)) return webSocket.cancel()
        abandonAttempts()
        socket = webSocket
        joined = true
        perform(channel.opened())
    }

    private fun failed(webSocket: WebSocket) {
        val lastAttempt = attempts.remove(webSocket) && attempts.isEmpty()
        if (webSocket === socket || lastAttempt) backOff()
    }

    private fun reconnect(delay: Long) {
        if (stopped) return
        abandonAttempts()
        socket?.cancel()
        socket = null
        joined = false
        failTexts()
        files.paused()
        retry?.cancel(false)
        changed(Status.Connecting)
        retry = executor.schedule(::open, delay, TimeUnit.SECONDS)
    }

    private fun failTexts() {
        val waiting = awaitedTexts.values.toList()
        awaitedTexts.clear()
        waiting.forEach { it(false) }
    }

    private fun backOff() {
        reconnect(wait)
        wait = (wait * 2).coerceAtMost(LONGEST_RETRY)
    }

    private fun perform(steps: List<Step>) {
        for (step in steps) {
            when (step) {
                is Step.Join -> if (socket?.send(step.request) != true) return backOff()

                is Step.Send -> {
                    val activeSocket = socket ?: return
                    if (!activeSocket.send(step.frame.toByteString())) return backOff()
                }

                is Step.Changed -> when (step.state) {
                    LinkState.WAITING_FOR_DESKTOP -> changed(Status.WaitingForDesktop)
                    LinkState.SECURED -> {
                        wait = FIRST_RETRY
                        changed(Status.Connected)
                    }

                    LinkState.REFUSED -> {
                        reconnect(LONGEST_RETRY)
                        changed(Status.Refused)
                        return
                    }
                }

                is Step.Dismiss -> dismiss(step.items)

                is Step.PullNotifications -> {
                    val requestedOn = socket ?: return
                    readActiveNotifications { notifications ->
                        run {
                            if (socket === requestedOn) {
                                perform(channel.activeNotifications(step.request, notifications))
                            }
                        }
                    }
                }

                is Step.PullPhotos -> {
                    val requestedOn = socket ?: return
                    recentPhotos { photos ->
                        run {
                            if (socket === requestedOn) {
                                perform(channel.recentPhotos(step.request, photos))
                            }
                        }
                    }
                }

                is Step.ReadPhoto -> {
                    val requestedOn = socket ?: return
                    readPhoto(step.photo) { data ->
                        run {
                            if (socket === requestedOn) {
                                perform(channel.photoData(step.request, data))
                            }
                        }
                    }
                }

                is Step.Reply -> {
                    val requestedOn = socket ?: return
                    reply(step.key, step.time, step.text) { result ->
                        run {
                            if (socket === requestedOn) {
                                perform(channel.replied(step.request, result))
                            }
                        }
                    }
                }

                is Step.Ring -> ring(step.ring)

                is Step.Locate -> {
                    val requestedOn = socket ?: return
                    locate { fix ->
                        run {
                            if (socket === requestedOn) {
                                perform(channel.located(step.request, fix))
                            }
                        }
                    }
                }

                is Step.SetDnd -> dnd(step.on)

                is Step.MediaControl -> mediaControl(step.session, step.action)

                is Step.SetMediaVolume -> setVolume(step.session, step.level)

                is Step.Named -> named(step.name)

                is Step.ShowText -> {
                    val requestedOn = socket ?: return
                    showText(step.text) { shown ->
                        run {
                            if (socket === requestedOn) {
                                perform(channel.textShown(step.request, shown))
                            }
                        }
                    }
                }

                is Step.ReadFile -> outgoing[step.token]?.let { source ->
                    files.read("${step.token}", source, step.offset.toLong(), step.length.toInt()) {
                        run { performFiles(channel.fileRead(step.token, step.offset, it)) }
                    }
                }

                is Step.FileSent -> outgoing.remove(step.token)?.let { source ->
                    files.sent("${step.token}", source, step.result)
                }

                is Step.CreateFile -> {
                    incoming = step.file
                    watchFiles()
                    files.create(step.file, step.name, step.size.toLong()) {
                        run { performFiles(channel.fileCreated(step.file, it)) }
                    }
                }

                is Step.WriteFile -> files.write(step.file, step.data, step.received.toLong()) {
                    run { performFiles(channel.fileWritten(step.file, it)) }
                }

                is Step.FinishFile -> files.finish(step.file) { problem ->
                    run {
                        if (problem == null && incoming == step.file) incoming = null
                        performFiles(channel.fileFinished(step.file, problem))
                    }
                }

                is Step.DropFile -> {
                    if (incoming == step.file) incoming = null
                    files.drop(step.file, step.result)
                }

                is Step.SetClipboard -> copied(step.text)

                is Step.TextDelivered -> awaitedTexts.remove(step.token)?.invoke(true)
                is Step.CallControl -> callControl(step.call, step.action)

                Step.StartScreen -> screenStart()

                Step.StopScreen -> screenStop()

                is Step.ScreenSeen -> screenSeen(step.frameId)

                Step.RefreshScreen -> screenRefresh()

                is Step.ScreenControl -> screenControl(step.control)

                Step.Reconnect -> return backOff()
            }
        }
    }

    private inner class Listener : WebSocketListener() {
        private fun current(webSocket: WebSocket, task: () -> Unit) = run {
            if (webSocket === socket) task()
        }

        override fun onOpen(webSocket: WebSocket, response: Response) = run { opened(webSocket) }

        override fun onMessage(webSocket: WebSocket, text: String) = current(webSocket) {
            perform(channel.receivedText(text))
        }

        override fun onMessage(webSocket: WebSocket, bytes: ByteString) = current(webSocket) {
            perform(channel.receivedFrame(bytes.toByteArray()))
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) =
            current(webSocket) { backOff() }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) =
            run { failed(webSocket) }
    }

    private companion object {
        const val FIRST_RETRY = 1L
        const val LONGEST_RETRY = 60L
        const val TEXT_TIMEOUT = 10L
        const val TEXT_ATTEMPTS = 10
        const val TEXT_RETRY_MILLIS = 300L
        const val FILE_ATTEMPTS = 10
        const val FILE_CHECK = 15L
    }
}
