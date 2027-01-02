package dev.tether.app

import android.content.Context

class Choices(context: Context) {
    private val own = context.packageName
    private val preferences = context.getSharedPreferences("choices", Context.MODE_PRIVATE)
    private val pcNames = context.getSharedPreferences("pc_names", Context.MODE_PRIVATE)

    private val announced =
        context.getSharedPreferences("announced_names", Context.MODE_PRIVATE)

    var allApps: Boolean
        get() = preferences.getBoolean("all", false)
        set(value) = preferences.edit().putBoolean("all", value).apply()

    var chosen: Set<String>
        get() = preferences.getStringSet("chosen", emptySet()).orEmpty().toSet()
        set(value) = preferences.edit().putStringSet("chosen", value).apply()

    var shareCalls: Boolean
        get() = preferences.getBoolean("share_calls", false)
        set(value) = preferences.edit().putBoolean("share_calls", value).apply()

    var sharePhotos: Boolean
        get() = preferences.getBoolean("share_photos", false)
        set(value) = preferences.edit().putBoolean("share_photos", value).apply()

    var ringPhone: Boolean
        get() = preferences.getBoolean("ring_phone", false)
        set(value) = preferences.edit().putBoolean("ring_phone", value).apply()

    var shareLocation: Boolean
        get() = preferences.getBoolean("share_location", false)
        set(value) = preferences.edit().putBoolean("share_location", value).apply()

    var allowReply: Boolean
        get() = preferences.getBoolean("allow_reply", false)
        set(value) = preferences.edit().putBoolean("allow_reply", value).apply()

    var allowDnd: Boolean
        get() = preferences.getBoolean("allow_dnd", false)
        set(value) = preferences.edit().putBoolean("allow_dnd", value).apply()

    var allowCallControl: Boolean
        get() = preferences.getBoolean("allow_call_control", false)
        set(value) = preferences.edit().putBoolean("allow_call_control", value).apply()

    var allowMedia: Boolean
        get() = preferences.getBoolean("allow_media", false)
        set(value) = preferences.edit().putBoolean("allow_media", value).apply()

    var receiveText: Boolean
        get() = preferences.getBoolean("receive_text", false)
        set(value) = preferences.edit().putBoolean("receive_text", value).apply()

    var receiveFiles: Boolean
        get() = preferences.getBoolean("receive_files", false)
        set(value) = preferences.edit().putBoolean("receive_files", value).apply()

    var receiveClipboard: Boolean
        get() = preferences.getBoolean("receive_clipboard", false)
        set(value) = preferences.edit().putBoolean("receive_clipboard", value).apply()

    var shareClipboard: Boolean
        get() = preferences.getBoolean("share_clipboard", false)
        set(value) = preferences.edit().putBoolean("share_clipboard", value).apply()

    var allowScreen: Boolean
        get() = preferences.getBoolean("allow_screen", false)
        set(value) = preferences.edit().putBoolean("allow_screen", value).apply()

    var shareSound: Boolean
        get() = preferences.getBoolean("share_sound", false)
        set(value) = preferences.edit().putBoolean("share_sound", value).apply()

    var soundTileAdded: Boolean
        get() = preferences.getBoolean("sound_tile_added", false)
        set(value) = preferences.edit().putBoolean("sound_tile_added", value).apply()

    val quietBySharing: Boolean
        get() = preferences.getBoolean("quiet_by_sharing", false)

    fun rememberQuiet(quiet: Boolean): Boolean =
        preferences.edit().putBoolean("quiet_by_sharing", quiet).commit()

    var allowScreenControl: Boolean
        get() = preferences.getBoolean("allow_screen_control", false)
        set(value) = preferences.edit().putBoolean("allow_screen_control", value).apply()

    fun forwards(app: String) =
        app != own && app != "com.android.systemui" && (allApps || app in chosen)

    fun pcName(id: String): String? =
        pcNames.getString(id, null)?.trim()?.takeIf { it.isNotEmpty() }

    fun setPcName(id: String, name: String) {
        val cleaned = name.trim()
        pcNames.edit().apply {
            if (cleaned.isEmpty()) remove(id) else putString(id, cleaned)
        }.apply()
    }

    fun removePcName(id: String) {
        pcNames.edit().remove(id).apply()
        announced.edit().remove(id).apply()
    }

    val announcedNames: Map<String, String>
        get() = announced.all.mapNotNull { (id, name) -> (name as? String)?.let { id to it } }.toMap()

    fun setAnnouncedName(id: String, name: String) = announced.edit().putString(id, name).apply()
}
