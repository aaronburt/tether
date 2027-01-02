package dev.tether.app

import android.Manifest
import android.app.NotificationManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentUris
import android.content.ContentValues
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.provider.CallLog
import android.provider.MediaStore
import android.provider.Settings
import android.service.notification.NotificationListenerService
import android.util.Log
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.Until
import okhttp3.OkHttpClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Assume.assumeNotNull
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.tether_core.MediaAction
import uniffi.tether_core.Notification
import uniffi.tether_core.NotificationRef
import uniffi.tether_core.PhoneChannel
import uniffi.tether_core.generatePhoneKeys
import uniffi.tether_core.readPairingCode
import java.io.ByteArrayOutputStream
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicInteger

@RunWith(AndroidJUnit4::class)
class EndToEndTest {
    private val app = ApplicationProvider.getApplicationContext<TetherApp>()
    private var sent = 0

    @Test
    fun twoDesktopsReceiveWhatThePhoneSendsAndNobodyElseDoes() {
        val codes = listOf("pairingCodeA", "pairingCodeB")
            .map { InstrumentationRegistry.getArguments().getString(it) }
        assumeNotNull(codes[0], codes[1])
        app.choices.allApps = false
        app.choices.chosen = setOf("com.android.shell")
        app.choices.shareCalls = false
        app.choices.ringPhone = false
        app.choices.allowMedia = false
        app.choices.shareLocation = false
        app.choices.allowDnd = false
        app.choices.sharePhotos = false
        app.choices.allowCallControl = false
        app.choices.allowScreen = false
        app.choices.allowScreenControl = false
        app.choices.shareSound = false
        app.choices.receiveText = false
        app.choices.receiveFiles = false
        app.choices.receiveClipboard = false
        app.choices.shareClipboard = false
        shell("cmd notification post -t Tether tether-e2e-before-link tether-e2e-before-link")
        shell("cmd notification allow_listener ${app.packageName}/${app.packageName}.NotificationForwarder")
        await("notification listener") {
            var connected = false
            InstrumentationRegistry.getInstrumentation().runOnMainSync {
                connected = app.links.notificationForwarder != null
            }
            connected
        }
        for (code in codes) {
            val keys = generatePhoneKeys()
            app.links.store.add(code!!, keys.privateKey, keys.publicKey)
        }
        assertEquals(codes, app.links.store.load().getOrThrow().map { it.code })

        ActivityScenario.launch(MainActivity::class.java).use {
            awaitBothDesktops()
            SystemClock.sleep(SETTLE)
            clearNotificationRestoredByPull()
            throughTheListener()
            silentNotificationsArriveOnlyIfTheyLast()
            theDebugMenuReachesTheDesktops()
            payloads()
            aReconnectMidway()
            aCopiedCodeIsRefused(codes[0]!!)
            aCallThroughTheObserver()
            theDesktopsRingAndFindThePhone()
            theDesktopsControlDoNotDisturb()
            theDesktopsStopAnIncomingCall()
            theDesktopsSeeScreenSharingToggle()
            theDesktopsSeeOptedInMedia()
            textTravelsBothWays()
            copiedTextTravelsBothWays()
            filesTravelBothWaysAcrossADroppedConnection()
            theDesktopsFetchTheNewestPhoto()
        }
        eachDesktopWatchesTheScreenThroughARotation()
        theTileMovesSoundToThePcAndBack()
    }

    @Test
    fun aPcIsReachedWithoutARelay() {
        val code = InstrumentationRegistry.getArguments().getString("pairingCodeDirect")
        assumeNotNull(code)
        assertEquals(true, readPairingCode(code!!).direct)
        val keys = generatePhoneKeys()
        val channel = PhoneChannel(code, keys.privateKey, keys.publicKey)
        assertEquals(2, channel.addresses().size)
        val executor = Executors.newSingleThreadScheduledExecutor()
        val seen = LinkedBlockingQueue<Status>()
        val client = LinkClient(channel, OkHttpClient(), executor) { seen.add(it) }
        fun until(wanted: Status) {
            val deadline = SystemClock.uptimeMillis() + PATIENCE
            while (true) {
                val left = deadline - SystemClock.uptimeMillis()
                val status = seen.poll(left.coerceAtLeast(0), TimeUnit.MILLISECONDS)
                assertNotNull("the PC was not reached: $wanted", status)
                if (status == wanted) return
            }
        }
        fun deliver(text: String) {
            client.notify(Notification(text, "Tether test", "Direct", text, 1))
            executor.submit {}.get()
            await("an acknowledgement of $text") { channel.unacknowledged() == 0u }
        }
        client.start()
        try {
            until(Status.Connected)
            deliver("tether-e2e-direct first")
            client.networkChanged()
            until(Status.Connecting)
            until(Status.Connected)
            deliver("tether-e2e-direct again")
        } finally {
            client.stop()
        }
    }

    private fun clearNotificationRestoredByPull() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        lateinit var key: String
        instrumentation.runOnMainSync {
            val forwarder = checkNotNull(app.links.notificationForwarder)
            val posted = checkNotNull(forwarder.activeNotifications.orEmpty().firstOrNull {
                it.packageName == "com.android.shell" && it.tag == "tether-e2e-before-link"
            }) { "The test notification was missing before dismissal" }
            key = posted.key
            forwarder.dismiss(listOf(NotificationRef(posted.key, posted.postTime)))
        }
        await("dismissal of the restored notification") {
            var dismissed = false
            instrumentation.runOnMainSync {
                val active = app.links.notificationForwarder?.activeNotifications
                dismissed = active != null && active.none { it.key == key }
            }
            dismissed
        }
    }

    private fun throughTheListener() {
        post("tether-e2e-chosen")
        app.choices.chosen = emptySet()
        post("tether-e2e-unchosen")
        app.choices.allApps = true
        post("tether-e2e-all")
        app.choices.allApps = false
    }

    private fun silentNotificationsArriveOnlyIfTheyLast() {
        val notifier = InstrumentationRegistry.getInstrumentation().context.packageName
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            shell("pm grant $notifier ${Manifest.permission.POST_NOTIFICATIONS}")
        }
        app.choices.chosen = setOf(notifier)
        try {
            shell(
                "am start-foreground-service -n $notifier/${SilentNotifier::class.java.name} " +
                    "--es brief tether-e2e-brief --es work tether-e2e-work --es lasting tether-e2e-lasting",
            )
            SystemClock.sleep(SETTLE * 3)
            await("an acknowledgement of tether-e2e-lasting") { app.links.unacknowledged() == 0 }
        } finally {
            app.choices.chosen = emptySet()
        }
    }

    private fun theDebugMenuReachesTheDesktops() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            shell("pm grant ${app.packageName} ${Manifest.permission.POST_NOTIFICATIONS}")
        }
        try {
            assertEquals(true, sendTestNotification(app, TestNotification.Message))
            assertEquals(true, sendTestNotification(app, TestNotification.Brief))
            SystemClock.sleep(SETTLE * 2)
            await("an acknowledgement of the message") { app.links.unacknowledged() == 0 }
        } finally {
            clearTestNotifications(app)
        }
    }

    private fun payloads() {
        app.links.icon("Tether test", appIcon(app, app.packageName)!!)
        send("empty", "")
        send("largest", "x".repeat(8192))
        send("mixed", "emoji 🙂👩‍👩‍👧 ქართული 中文 العربية tether-secret-phrase")
        send("twice", "tether-secret-phrase said twice")
        send("twice", "tether-secret-phrase said twice")
        repeat(150) { send("first half $it", "tether-secret-phrase $it") }
    }

    private fun aReconnectMidway() {
        app.links.stop()
        app.links.sync()
        awaitBothDesktops()
        repeat(150) { send("second half $it", "tether-secret-phrase $it") }
    }

    private fun aCopiedCodeIsRefused(code: String) {
        val keys = generatePhoneKeys()
        val channel = PhoneChannel(code, keys.privateKey, keys.publicKey)
        val executor = Executors.newSingleThreadScheduledExecutor()
        val seen = mutableSetOf<Status>()
        val impostor = LinkClient(channel, OkHttpClient(), executor) {
            synchronized(seen) { seen.add(it) }
        }
        impostor.start()
        SystemClock.sleep(SETTLE)
        impostor.stop()
        synchronized(seen) { assertFalse(Status.Connected in seen) }
        awaitBothDesktops()
        send("after the copy", "tether-secret-phrase still mine")
    }

    private fun aCallThroughTheObserver() {
        shell("pm grant ${app.packageName} ${Manifest.permission.READ_CALL_LOG}")
        assertEquals(
            PackageManager.PERMISSION_GRANTED,
            app.checkSelfPermission(Manifest.permission.READ_CALL_LOG),
        )
        assertNotEquals(
            PackageManager.PERMISSION_GRANTED,
            app.checkSelfPermission(Manifest.permission.READ_CONTACTS),
        )
        app.choices.shareCalls = true
        LinkService.refresh(app)
        try {
            SystemClock.sleep(SETTLE)
            val number = "555-0199"
            val time = System.currentTimeMillis()
            val duration = 0L
            shell(
                "content insert --uri content://call_log/calls " +
                    "--bind number:s:$number " +
                    "--bind date:l:$time " +
                    "--bind duration:l:$duration " +
                    "--bind type:i:3",
            )
            val key = callKey(number, time)
            val digest = MessageDigest.getInstance("SHA-256")
                .digest("$key\u0000missed\u0000$number\u0000\u0000$duration".toByteArray())
            Log.i("TetherE2ECall", "call_hash " + digest.joinToString("") { "%02x".format(it) })
            SystemClock.sleep(SETTLE)
        } finally {
            app.choices.shareCalls = false
            LinkService.refresh(app)
        }
    }

    private fun theDesktopsRingAndFindThePhone() {
        for (permission in listOf(
            Manifest.permission.ACCESS_COARSE_LOCATION,
            Manifest.permission.ACCESS_FINE_LOCATION,
            Manifest.permission.ACCESS_BACKGROUND_LOCATION,
        )) {
            shell("pm grant ${app.packageName} $permission")
        }
        app.choices.ringPhone = true
        app.choices.shareLocation = true
        var rang = false
        try {
            LinkService.refresh(app)
            await("the phone to ring") {
                rang = rang || app.links.ringing
                rang
            }
            await("a desktop to stop the ringing") { !app.links.ringing }
            SystemClock.sleep(SETTLE * 3)
        } finally {
            app.choices.ringPhone = false
            app.choices.shareLocation = false
            LinkService.refresh(app)
        }
    }

    private fun theDesktopsStopAnIncomingCall() {
        for (permission in listOf(
            Manifest.permission.READ_PHONE_STATE,
            Manifest.permission.ANSWER_PHONE_CALLS,
            Manifest.permission.READ_CALL_LOG,
        )) {
            shell("pm grant ${app.packageName} $permission")
        }
        app.choices.allowCallControl = true
        try {
            LinkService.refresh(app)
            await("call control to be offered") { app.links.callState().available }
            SystemClock.sleep(SETTLE)

            anAppCallIsNamedOnlyWhenTheAppIsChosen()

            host("call $SILENCED_CALLER")
            await("a desktop to silence the call") {
                app.links.callState().incoming?.silenced == true
            }
            await("Android to mute the ringer") {
                app.links.notificationForwarder?.currentListenerHints ==
                    NotificationListenerService.HINT_HOST_DISABLE_CALL_EFFECTS
            }
            host("silenced")
            SystemClock.sleep(SETTLE)
            host("cancel $SILENCED_CALLER")
            await("the silenced call to end") { app.links.callState().incoming == null }
            await("the ringer to be restored") {
                app.links.notificationForwarder?.currentListenerHints == 0
            }
            SystemClock.sleep(SETTLE)

            host("call $DECLINED_CALLER")
            var rang = false
            await("a desktop to decline the call") {
                val incoming = app.links.callState().incoming
                rang = rang || incoming != null
                rang && incoming == null
            }
            SystemClock.sleep(SETTLE)
        } finally {
            host("cancel $SILENCED_CALLER")
            host("cancel $DECLINED_CALLER")
            app.choices.allowCallControl = false
            LinkService.refresh(app)
        }
    }

    private fun anAppCallIsNamedOnlyWhenTheAppIsChosen() {
        val caller = InstrumentationRegistry.getInstrumentation().context.packageName
        try {
            app.choices.chosen = emptySet()
            assertEquals("", nameShownForAnAppCall(caller, "tether-e2e-unchosen-caller"))
            app.choices.chosen = setOf(caller)
            assertEquals(APP_CALLER, nameShownForAnAppCall(caller, APP_CALLER))
        } finally {
            app.choices.chosen = emptySet()
        }
    }

    private fun nameShownForAnAppCall(packageName: String, name: String): String {
        shell(
            "am start-foreground-service -n $packageName/${AppCaller::class.java.name} --es caller $name",
        )
        await("an app call that the PC cannot decline") {
            app.links.callState().incoming?.canDecline == false
        }
        val incoming = checkNotNull(app.links.callState().incoming)
        assertEquals("", incoming.number)
        await("the app call to end") { app.links.callState().incoming == null }
        SystemClock.sleep(SETTLE)
        return incoming.name
    }

    private fun host(request: String) {
        Log.i("TetherE2EHost", request)
    }

    private fun theDesktopsControlDoNotDisturb() {
        shell("cmd notification allow_dnd ${app.packageName}")
        shell("cmd notification set_dnd off")
        app.choices.allowDnd = true
        var turnedOn = false
        try {
            LinkService.refresh(app)
            await("a desktop to turn Do not disturb on") {
                val state = app.links.dndState()
                turnedOn = turnedOn || (state.available && state.on && state.canTurnOff)
                turnedOn
            }
            await("a desktop to turn Do not disturb off") {
                val state = app.links.dndState()
                state.available && !state.on
            }
            SystemClock.sleep(SETTLE)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
                shell("cmd notification set_dnd on")
                await("manual Do not disturb to be reported as not turn-off-able") {
                    val state = app.links.dndState()
                    state.available && state.on && !state.canTurnOff
                }
                SystemClock.sleep(SETTLE)
                shell("cmd notification set_dnd off")
                await("manual Do not disturb to turn off") {
                    val state = app.links.dndState()
                    state.available && !state.on
                }
            }
        } finally {
            app.choices.allowDnd = false
            LinkService.refresh(app)
            shell("cmd notification set_dnd off")
            shell("cmd notification disallow_dnd ${app.packageName}")
        }
    }

    private fun theDesktopsSeeScreenSharingToggle() {
        try {
            app.choices.allowScreen = true
            LinkService.refresh(app)
            SystemClock.sleep(SETTLE)
            app.choices.allowScreen = false
            LinkService.refresh(app)
            SystemClock.sleep(SETTLE)
        } finally {
            app.choices.allowScreen = false
            app.choices.allowScreenControl = false
            LinkService.refresh(app)
        }
    }

    private fun eachDesktopWatchesTheScreenThroughARotation() {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        shell("appops set ${app.packageName} PROJECT_MEDIA allow")
        shell("pm grant ${app.packageName} ${Manifest.permission.RECORD_AUDIO}")
        app.choices.allowScreen = true
        app.choices.shareSound = true
        try {
            LinkService.refresh(app)
            SystemClock.sleep(SETTLE)
            thePhoneGoesQuietAndComesBack()
            TonePlayer.start(::shell)
            for (desktop in app.links.store.load().getOrThrow()) {
                app.startActivity(
                    Intent(app, MainActivity::class.java)
                        .setAction(ScreenShareService.ACTION_REQUEST_SCREEN)
                        .putExtra(ScreenShareService.EXTRA_PC_ID, desktop.id)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                )
                await("the screen to be shared") { ScreenShareService.active }
                shell("am start -W -a ${Settings.ACTION_SETTINGS}")
                SystemClock.sleep(SETTLE)
                device.setOrientationLeft()
                await("the screen to turn") { !device.isNaturalOrientation }
                SystemClock.sleep(SETTLE)
                device.setOrientationNatural()
                await("the screen to turn back") { device.isNaturalOrientation }
                SystemClock.sleep(SETTLE)
                assertTrue("sharing survives a rotation", ScreenShareService.active)
                val playsSound = app.links.screenPlaysSound(desktop.id)
                assertEquals("only a PC that plays the sound silences the phone", playsSound, phoneIsQuiet())
                if (!playsSound) soundOfAnotherAppIsCapturedUntilItStops()
                ScreenShareService.stop(app)
                await("sharing to stop") { !ScreenShareService.active }
                SystemClock.sleep(SETTLE)
                assertFalse("the phone plays again after sharing", phoneIsQuiet())
            }
        } finally {
            TonePlayer.stop(::shell)
            ScreenShareService.stop(app)
            app.choices.shareSound = false
            device.unfreezeRotation()
            device.pressHome()
            app.choices.allowScreen = false
            LinkService.refresh(app)
            shell("appops set ${app.packageName} PROJECT_MEDIA default")
        }
    }

    private fun theTileMovesSoundToThePcAndBack() {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        val tile = "${app.packageName}/${SoundTile::class.java.name}"
        fun choose(name: String) {
            shell("cmd statusbar expand-settings")
            SystemClock.sleep(SETTLE)
            picture(device, if (name == "This phone") "tile-on-pc" else "tile-on-phone")
            shell("cmd statusbar click-tile $tile")
            val place = device.wait(Until.findObject(By.text(name)), PATIENCE)
            SystemClock.sleep(1_000)
            picture(device, if (name == "This phone") "sound-on-pc" else "sound-on-phone")
            assertNotNull("$name is offered", place)
            place.click()
        }
        shell("appops set ${app.packageName} PROJECT_MEDIA allow")
        shell("pm grant ${app.packageName} ${Manifest.permission.RECORD_AUDIO}")
        shell("cmd statusbar add-tile $tile")
        try {
            val (hears, cannot) = app.links.soundPlaces().filter { it.pcId != null }
                .partition { it.problem == null }
            assertEquals("only one desktop plays sound", 1, hears.size)
            assertEquals(listOf("can't play sound"), cannot.map { it.problem })
            val pc = hears.single()
            assertNull(app.links.soundPlaysOn())
            TonePlayer.start(::shell)

            choose(pc.name)
            await("the sound to move to the PC") { SoundShareService.pcId == pc.pcId }
            SystemClock.sleep(SETTLE)
            assertFalse("the screen stays private", ScreenShareService.active)
            assertFalse(app.choices.allowScreen)
            assertTrue("the phone is quiet while the PC plays", phoneIsQuiet())
            assertEquals(pc.pcId, app.links.soundPlaysOn())

            app.links.reconnect()
            SystemClock.sleep(700)
            awaitBothDesktops()
            SystemClock.sleep(SETTLE)
            assertEquals("a short drop keeps the PC", pc.pcId, SoundShareService.pcId)

            choose("This phone")
            await("the sound to come back") { SoundShareService.pcId == null }
            SystemClock.sleep(SETTLE)
            assertFalse("the phone plays again", phoneIsQuiet())
        } finally {
            TonePlayer.stop(::shell)
            SoundShareService.stop()
            shell("cmd statusbar remove-tile $tile")
            shell("cmd statusbar collapse")
            shell("appops set ${app.packageName} PROJECT_MEDIA default")
        }
    }

    private fun picture(device: UiDevice, name: String) {
        InstrumentationRegistry.getArguments().getString("additionalTestOutputDir")?.let {
            File(it).mkdirs()
            device.takeScreenshot(File(it, "$name.png"))
        }
    }

    private val audio get() = app.getSystemService(AudioManager::class.java)

    private fun phoneIsQuiet() = audio.isStreamMute(AudioManager.STREAM_MUSIC)

    private fun thePhoneGoesQuietAndComesBack() {
        val before = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
        assertTrue("the phone starts with its volume up", before > 0)

        QuietPhone(app, app.choices).start()
        assertTrue("the phone goes quiet", phoneIsQuiet())
        QuietPhone(app, app.choices).end()
        assertFalse("a restarted app brings the sound back", phoneIsQuiet())
        assertEquals(before, audio.getStreamVolume(AudioManager.STREAM_MUSIC))

        val quiet = QuietPhone(app, app.choices)
        quiet.start()
        audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_RAISE, 0)
        quiet.start()
        assertFalse("volume up brings the sound back during sharing", phoneIsQuiet())
        quiet.end()
        assertFalse(phoneIsQuiet())

        audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_MUTE, 0)
        quiet.start()
        quiet.end()
        assertTrue("a phone its owner muted stays muted", phoneIsQuiet())
        audio.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_UNMUTE, 0)
        audio.setStreamVolume(AudioManager.STREAM_MUSIC, before, 0)
    }

    private fun soundOfAnotherAppIsCapturedUntilItStops() {
        val packets = LinkedBlockingQueue<ByteArray>()
        val audibleBlocks = AtomicInteger()
        var failures = 0
        var sends = true
        val source = checkNotNull(
            SoundSource.open(
                checkNotNull(ScreenShareService.currentProjection),
                wanted = { sends },
                send = { packets += it },
                audible = { audibleBlocks.incrementAndGet() },
                failed = { failures++ },
            ),
        )
        try {
            SystemClock.sleep(SETTLE)
            val heard = HeardSound.decode(packets.drain())
            Log.i(HeardSound.LOG, "sound played aloud: $heard")
            heard.assertIsTheTone()
            assertTrue("the tone is audible", audibleBlocks.get() > 0)

            app.quietPhone.start()
            SystemClock.sleep(SETTLE / 4)
            packets.clear()
            SystemClock.sleep(SETTLE)
            val whileQuiet = HeardSound.decode(packets.drain())
            Log.i(HeardSound.LOG, "sound on a quiet phone: $whileQuiet")
            whileQuiet.assertIsTheTone()
            app.quietPhone.end()

            val before = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, 0, 0)
            SystemClock.sleep(SETTLE)
            Log.i(HeardSound.LOG, "sound at volume 0: ${HeardSound.decode(packets.drain())}")
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, before, 0)

            sends = false
            SystemClock.sleep(SETTLE / 4)
            packets.clear()
            SystemClock.sleep(SETTLE / 4)
            assertEquals("sound is left out while pictures wait", 0, packets.size)
            sends = true
            SystemClock.sleep(SETTLE / 4)
            assertTrue("sound goes on after a wait", packets.isNotEmpty())

            TonePlayer.stop(::shell)
            SystemClock.sleep(SETTLE)
            packets.clear()
            audibleBlocks.set(0)
            SystemClock.sleep(SETTLE / 2)
            assertEquals("nothing is sent in silence", 0, packets.size)
            assertEquals("silence does not quiet the phone", 0, audibleBlocks.get())
            assertEquals(0, failures)
        } finally {
            source.close()
        }
    }

    private fun LinkedBlockingQueue<ByteArray>.drain() = mutableListOf<ByteArray>().also { drainTo(it) }

    private fun theDesktopsSeeOptedInMedia() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val monitor = app.links.media
        val session = MediaSession(app, "tether-e2e-player")
        val pauses = AtomicInteger()
        val skips = AtomicInteger()
        val playback = PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY_PAUSE)
        fun allow(enabled: Boolean) = instrumentation.runOnMainSync {
            app.choices.allowMedia = enabled
            app.links.refreshMedia()
        }
        try {
            session.setCallback(object : MediaSession.Callback() {
                override fun onPause() {
                    pauses.incrementAndGet()
                    session.setPlaybackState(playback.setState(PlaybackState.STATE_PAUSED, 0, 0f).build())
                }

                override fun onSkipToNext() {
                    skips.incrementAndGet()
                }
            }, Handler(Looper.getMainLooper()))
            session.setMetadata(
                MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, "tether-e2e-track")
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, "test artist")
                    .putBitmap(MediaMetadata.METADATA_KEY_ART, Bitmap.createBitmap(120, 120, Bitmap.Config.ARGB_8888))
                    .build(),
            )
            session.setPlaybackState(playback.setState(PlaybackState.STATE_PLAYING, 0, 1f).build())
            session.isActive = true
            assertNull(monitor.current)
            allow(true)
            await("the media session") { monitor.current?.title == "tether-e2e-track" }
            val track = checkNotNull(monitor.current)
            assertEquals("test artist", track.artist)
            assertNotNull(track.artwork)
            assertEquals(true, track.playing)
            instrumentation.runOnMainSync {
                monitor.control(track.session + 1u, MediaAction.PAUSE)
                monitor.control(track.session, MediaAction.NEXT)
                monitor.control(track.session, MediaAction.PAUSE)
            }
            await("media pause") { monitor.current?.playing == false }
            assertEquals(1, pauses.get())
            assertEquals(0, skips.get())
            theVolumeFollowsThePcUntilItsSoundPlaysThere()
            allow(false)
            assertNull(monitor.current)
            allow(true)
            await("a new media session") { monitor.current?.title == track.title }
            assertNotEquals(track.session, monitor.current?.session)
        } finally {
            allow(false)
            session.release()
        }
    }

    private fun theVolumeFollowsThePcUntilItsSoundPlaysThere() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val monitor = app.links.media
        val session = checkNotNull(monitor.current).session
        val before = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
        val max = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
        fun level() = monitor.volume?.level?.toInt()
        fun ask(session: UInt, level: Int) =
            instrumentation.runOnMainSync { monitor.setVolume(session, level.toUInt()) }
        try {
            await("the phone's volume") { level() == before }
            assertEquals(max.toUInt(), monitor.volume?.max)
            val wanted = if (before == 3) 4 else 3
            ask(session + 1u, wanted)
            ask(session, max + 1)
            assertEquals(before, audio.getStreamVolume(AudioManager.STREAM_MUSIC))
            ask(session, wanted)
            await("the level a PC chose") {
                audio.getStreamVolume(AudioManager.STREAM_MUSIC) == wanted && level() == wanted
            }
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, 2, 0)
            await("a change made on the phone") { level() == 2 }

            app.quietPhone.start()
            instrumentation.runOnMainSync {
                monitor.control(session, MediaAction.VOLUME_UP)
                monitor.control(session, MediaAction.VOLUME_DOWN)
                monitor.setVolume(session, wanted.toUInt())
            }
            assertTrue("a PC can't bring the echo back", phoneIsQuiet())
            await("the volume to be left to the PC") {
                monitor.volume == null && MediaAction.VOLUME_UP !in monitor.current!!.actions
            }
            SystemClock.sleep(SETTLE)
            assertTrue("the phone stays quiet", phoneIsQuiet())
            app.quietPhone.end()
            await("the volume to come back") {
                level() == 2 && MediaAction.VOLUME_UP in monitor.current!!.actions
            }
        } finally {
            app.quietPhone.end()
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, before, 0)
        }
    }

    private fun textTravelsBothWays() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            shell("pm grant ${app.packageName} ${Manifest.permission.POST_NOTIFICATIONS}")
        }
        val manager = app.getSystemService(NotificationManager::class.java)
        app.choices.receiveText = true
        try {
            LinkService.refresh(app)
            await("a link from a desktop") {
                manager.activeNotifications.any {
                    it.notification.extras.getCharSequence(android.app.Notification.EXTRA_TEXT)
                        ?.toString() == "https://tether-secret-phrase.example/"
                }
            }
            for (pairing in app.links.store.load().getOrThrow()) {
                val delivered = CompletableFuture<Boolean>()
                app.links.shareText(pairing.id, "tether-secret-phrase from the phone") {
                    delivered.complete(it)
                }
                assertEquals(true, delivered.get(PATIENCE, TimeUnit.MILLISECONDS))
            }
            SystemClock.sleep(SETTLE)
        } finally {
            app.choices.receiveText = false
            LinkService.refresh(app)
        }
    }

    private fun copiedTextTravelsBothWays() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val clipboard = app.getSystemService(ClipboardManager::class.java)
        var shell: CopiesSeenByShell? = null
        try {
            clipboard.setPrimaryClip(ClipData.newPlainText("test", "tether-e2e-not-shared"))
            app.choices.receiveClipboard = true
            app.choices.shareClipboard = true
            LinkService.refresh(app)
            await("what a desktop copied") {
                var copied: String? = null
                instrumentation.runOnMainSync {
                    copied = clipboard.primaryClip?.getItemAt(0)?.text?.toString()
                }
                copied == "tether-secret-phrase copied on the desktop"
            }
            SystemClock.sleep(SETTLE)
            instrumentation.runOnMainSync {
                app.links.clipboard.serve(object : IClipboardAccess.Stub() {
                    override fun destroy() = Unit

                    override fun watch(listener: IClipboardListener) {
                        shell = CopiesSeenByShell(listener::copied)
                    }
                })
            }
            checkNotNull(shell).awaitStart()
            copyFromPc(app, "tether-secret-phrase from another desktop")
            SystemClock.sleep(SETTLE)
            clipboard.setPrimaryClip(
                ClipData.newPlainText("test", "tether-secret-phrase copied on the phone"),
            )
            SystemClock.sleep(SETTLE)
        } finally {
            app.choices.receiveClipboard = false
            app.choices.shareClipboard = false
            LinkService.refresh(app)
            shell?.close()
        }
    }

    private fun filesTravelBothWaysAcrossADroppedConnection() {
        val manager = app.getSystemService(NotificationManager::class.java)
        fun noticed(what: String) = manager.activeNotifications.count {
            it.notification.extras.getCharSequence(android.app.Notification.EXTRA_TEXT)
                ?.contains(what) == true
        }
        val content = buildString {
            repeat(90_000) { append("tether-secret-phrase from the phone $it\n") }
        }.toByteArray()
        val fromPhone = save("tether-e2e-from-phone.txt", content)
        logFile("sent", content)
        try {
            for (pairing in app.links.store.load().getOrThrow()) {
                val started = CompletableFuture<Boolean>()
                val opened = checkNotNull(OutgoingFile.open(app, fromPhone))
                app.links.sendFiles(pairing.id, listOf(opened)) { started.complete(it) }
                assertEquals(true, started.get(PATIENCE, TimeUnit.MILLISECONDS))
            }
            SystemClock.sleep(700)
            app.links.reconnect()
            await("both desktops to save the file") { noticed("Sent to") == 2 }

            app.choices.receiveFiles = true
            LinkService.refresh(app)
            await("a file from a desktop") { noticed(" of ") > 0 }
            SystemClock.sleep(700)
            app.links.reconnect()
            await("a file from both desktops") { noticed("saved in Downloads") == 2 }
            val received = downloads("tether-e2e-from-desktop%")
            assertEquals(2, received.size)
            for (uri in received) {
                logFile("received", app.contentResolver.openInputStream(uri)!!.use { it.readBytes() })
                app.contentResolver.delete(uri, null, null)
            }
            SystemClock.sleep(SETTLE)
        } finally {
            app.choices.receiveFiles = false
            LinkService.refresh(app)
            app.contentResolver.delete(fromPhone, null, null)
        }
    }

    private fun save(name: String, content: ByteArray): Uri {
        val file = IncomingFile.create(app, name, content.size.toLong())
        file.write(content)
        file.finish()
        return file.uri
    }

    private fun downloads(name: String): List<Uri> = app.contentResolver.query(
        MediaStore.Downloads.EXTERNAL_CONTENT_URI,
        arrayOf(MediaStore.MediaColumns._ID),
        "${MediaStore.MediaColumns.DISPLAY_NAME} LIKE ?",
        arrayOf(name),
        null,
    )!!.use { cursor ->
        generateSequence { if (cursor.moveToNext()) cursor.getLong(0) else null }
            .map { ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, it) }
            .toList()
    }

    private fun logFile(what: String, content: ByteArray) {
        val digest = MessageDigest.getInstance("SHA-256").digest(content)
        Log.i(
            "TetherE2EFile",
            "file_hash $what ${content.size} " + digest.joinToString("") { "%02x".format(it) },
        )
    }

    private fun theDesktopsFetchTheNewestPhoto() {
        val permission = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.READ_MEDIA_IMAGES
        } else {
            Manifest.permission.READ_EXTERNAL_STORAGE
        }
        shell("pm grant ${app.packageName} $permission")
        val picture = ByteArrayOutputStream().also { output ->
            val noise = java.util.Random(7)
            val pixels = IntArray(600 * 600) { noise.nextInt() or -0x1000000 }
            Bitmap.createBitmap(pixels, 600, 600, Bitmap.Config.ARGB_8888)
                .compress(Bitmap.CompressFormat.PNG, 100, output)
        }.toByteArray()
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, "tether-e2e-photo-${System.currentTimeMillis()}.png")
            put(MediaStore.Images.Media.MIME_TYPE, "image/png")
        }
        val resolver = app.contentResolver
        val uri = checkNotNull(resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values))
        try {
            checkNotNull(resolver.openOutputStream(uri)).use { it.write(picture) }
            val digest = MessageDigest.getInstance("SHA-256").digest(picture)
            Log.i(
                "TetherE2EPhoto",
                "photo_hash ${picture.size} " + digest.joinToString("") { "%02x".format(it) },
            )
            app.choices.sharePhotos = true
            LinkService.refresh(app)
            SystemClock.sleep(SETTLE * 3)
        } finally {
            app.choices.sharePhotos = false
            LinkService.refresh(app)
            SystemClock.sleep(SETTLE)
            resolver.delete(uri, null, null)
        }
    }

    private fun callKey(number: String, time: Long): String {
        val found = app.contentResolver.query(
            CallLog.Calls.CONTENT_URI,
            arrayOf(CallLog.Calls._ID),
            "${CallLog.Calls.NUMBER} = ? AND ${CallLog.Calls.DATE} = ?",
            arrayOf(number, time.toString()),
            "${CallLog.Calls.DATE} DESC",
        )?.use { cursor ->
            val idColumn = cursor.getColumnIndex(CallLog.Calls._ID)
            if (idColumn >= 0 && cursor.moveToFirst()) cursor.getString(idColumn) else null
        }
        assertNotNull("inserted call $number at $time was not found in call log", found)
        return found!!
    }

    private fun send(title: String, text: String) {
        val number = sent++
        app.links.notify(Notification("e2e-$number", "Tether test", title, text, 0))
        val digest = MessageDigest.getInstance("SHA-256")
            .digest("Tether test\u0000$title\u0000$text".toByteArray())
        Log.i("TetherE2E", "hash " + digest.joinToString("") { "%02x".format(it) })
        SystemClock.sleep(5)
        await("an acknowledgement of number $number") { app.links.unacknowledged() == 0 }
    }

    private fun post(phrase: String) {
        shell("cmd notification post -t Tether $phrase $phrase")
        SystemClock.sleep(SETTLE)
        await("an acknowledgement of $phrase") { app.links.unacknowledged() == 0 }
    }

    private fun awaitBothDesktops() = await("both desktops") {
        val statuses = app.links.statuses.value.values
        statuses.size == 2 && statuses.all { it == Status.Connected }
    }

    private fun shell(command: String) {
        val output = InstrumentationRegistry.getInstrumentation().uiAutomation
            .executeShellCommand(command)
        ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes() }
    }

    private fun await(what: String, condition: () -> Boolean) {
        val deadline = SystemClock.elapsedRealtime() + PATIENCE
        while (!condition()) {
            if (SystemClock.elapsedRealtime() > deadline) fail("timed out waiting for $what")
            SystemClock.sleep(20)
        }
    }

    private companion object {
        const val SETTLE = 4_000L
        const val APP_CALLER = "tether-e2e-caller"
        const val SILENCED_CALLER = "5550101"
        const val DECLINED_CALLER = "5550102"
        const val PATIENCE = 30_000L
    }
}
