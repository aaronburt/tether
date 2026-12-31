package dev.tether.app

import android.app.Notification
import android.app.NotificationManager
import android.content.ComponentName
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import uniffi.tether_core.Notification as Forwarded
import uniffi.tether_core.NotificationRef
import uniffi.tether_core.ReplyResult
import uniffi.tether_core.notificationSnapshotLimit

fun isMediaPlayer(notification: Notification) =
    notification.extras.containsKey(Notification.EXTRA_MEDIA_SESSION)

class NotificationForwarder : NotificationListenerService() {
    private val app get() = application as TetherApp
    private val shown = mutableMapOf<String, Forwarded>()
    private val pulled = mutableMapOf<String, Forwarded>()
    private val working = mutableMapOf<String, Pair<String, String>>()
    private val icons = mutableMapOf<String, ByteArray?>()
    private val hold by lazy { NotificationHold(this, ::mirror) }

    override fun onListenerConnected() {
        app.links.notificationForwarder = this
        app.links.refreshMedia()
        if (app.links.store.load().getOrNull()?.isNotEmpty() == true) LinkService.refresh(this)
    }

    override fun onListenerDisconnected() {
        if (app.links.notificationForwarder === this) {
            app.links.notificationForwarder = null
            app.links.refreshMedia()
        }
        (shown.keys + pulled.keys).forEach { app.links.replyable(it, 0, false) }
        shown.clear()
        pulled.clear()
        working.clear()
        hold.clear()
    }

    fun reconnect() {
        requestUnbind()
        requestRebind(ComponentName(this, NotificationForwarder::class.java))
    }

    fun reply(key: String, time: Long, text: String): ReplyResult {
        return try {
            val posted = getActiveNotifications(arrayOf(key)).orEmpty().firstOrNull()
                ?: return ReplyResult.GONE
            val mirrored = listOfNotNull(shown[key], pulled[key]).firstOrNull { it.time == time }
                ?: return ReplyResult.GONE
            val current = forwarded(posted) ?: return ReplyResult.GONE
            if (current.title != mirrored.title || current.text != mirrored.text) {
                return ReplyResult.GONE
            }
            val action = replyAction(posted.notification) ?: return ReplyResult.GONE
            if (sendReply(this, action, text)) ReplyResult.SENT else ReplyResult.FAILED
        } catch (_: SecurityException) {
            ReplyResult.FAILED
        }
    }

    fun dismiss(items: List<NotificationRef>) {
        val requested = items.associate { it.key to it.time }
        try {
            val keys = getActiveNotifications(requested.keys.toTypedArray()).orEmpty()
                .filter { posted ->
                    val wasMirrored = shown[posted.key]?.time == posted.postTime ||
                        pulled[posted.key]?.time == posted.postTime
                    wasMirrored && requested[posted.key] == posted.postTime &&
                        posted.isClearable && eligible(posted)
                }
                .map { it.key }
            if (keys.isNotEmpty()) cancelNotifications(keys.toTypedArray())
        } catch (_: SecurityException) {
            onListenerDisconnected()
        }
    }

    fun silenceCalls(on: Boolean): Boolean = runCatching {
        requestListenerHints(if (on) HINT_HOST_DISABLE_CALL_EFFECTS else 0)
    }.isSuccess

    fun ringingAppCall(): AppCall? {
        val active = try {
            activeNotifications.orEmpty()
        } catch (_: SecurityException) {
            return null
        }
        return active.sortedByDescending { it.postTime }.firstNotNullOfOrNull(::appCall)
    }

    private fun appCall(posted: StatusBarNotification): AppCall? {
        val call = incomingAppCall(posted.notification) ?: return null
        if (!makesOwnCalls(this, posted.packageName)) return null
        return if (app.choices.forwards(posted.packageName)) call else AppCall("")
    }

    private fun eligible(posted: StatusBarNotification): Boolean {
        return posted.notification.flags and Notification.FLAG_GROUP_SUMMARY == 0 &&
            !isBackgroundWork(posted.notification, !alerts(posted.key)) &&
            working[posted.key] != content(posted.notification) &&
            !isMediaPlayer(posted.notification) &&
            (app.choices.forwards(posted.packageName) || isTestNotification(this, posted))
    }

    fun activeForMirroring(): List<Forwarded>? {
        val active = try {
            activeNotifications ?: return null
        } catch (_: SecurityException) {
            return null
        }
        return active.sortedByDescending { it.postTime }.asSequence()
            .filterNot { it.key in hold }
            .mapNotNull { posted -> forwarded(posted)?.let { posted to it } }
            .take(notificationSnapshotLimit().toInt())
            .map { (posted, notification) ->
                pulled[notification.key] = notification
                sendIcon(posted.packageName, notification.app)
                offerReply(posted, notification)
                notification
            }
            .toList()
    }

    override fun onNotificationPosted(posted: StatusBarNotification) {
        if (appCall(posted) != null) app.links.appCallShown()
        if (isBackgroundWork(posted.notification, !alerts(posted.key))) {
            working[posted.key] = content(posted.notification)
            hold.drop(posted.key)
            withdraw(posted.key)
            return
        }
        if (working[posted.key] == content(posted.notification)) return
        working.remove(posted.key)
        if (forwarded(posted) != null && posted.key !in shown && !alerts(posted.key)) {
            hold.hold(posted)
        } else {
            hold.drop(posted.key)
            mirror(posted)
        }
    }

    private fun alerts(key: String): Boolean {
        val ranking = Ranking()
        return !currentRanking.getRanking(key, ranking) ||
            ranking.importance >= NotificationManager.IMPORTANCE_DEFAULT
    }

    private fun mirror(posted: StatusBarNotification) {
        val notification = forwarded(posted) ?: return
        val previous = shown[notification.key]
        if (previous?.title == notification.title && previous.text == notification.text) {
            offerReply(posted, previous)
            return
        }
        shown[notification.key] = notification
        sendIcon(posted.packageName, notification.app)
        app.links.notify(notification)
        offerReply(posted, notification)
    }

    private fun offerReply(posted: StatusBarNotification, mirrored: Forwarded) {
        app.links.replyable(mirrored.key, mirrored.time, replyAction(posted.notification) != null)
    }

    override fun onNotificationRemoved(removed: StatusBarNotification) {
        working.remove(removed.key)
        hold.drop(removed.key)
        withdraw(removed.key)
    }

    private fun withdraw(key: String) {
        val wasPulled = pulled.remove(key) != null
        if (shown.remove(key) != null || wasPulled) app.links.remove(key)
    }

    private fun content(notification: Notification): Pair<String, String> {
        val extras = notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = (
            extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
                ?: extras.getCharSequence(Notification.EXTRA_TEXT)
            )?.toString().orEmpty()
        return title to text
    }

    private fun forwarded(posted: StatusBarNotification): Forwarded? {
        if (!eligible(posted)) return null

        val (title, text) = content(posted.notification)
        if (title.isEmpty() && text.isEmpty()) return null

        return Forwarded(posted.key, label(posted.packageName), title, text, posted.postTime)
    }

    private fun sendIcon(packageName: String, label: String) {
        icons.getOrPut(packageName) { appIcon(this, packageName) }
            ?.let { app.links.icon(label, it) }
    }

    private fun label(name: String) = runCatching {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(name, 0)).toString()
    }.getOrDefault(name)
}
