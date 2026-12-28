package dev.tether.app

import android.content.Context

class Choices(context: Context) {
    private val own = context.packageName
    private val preferences = context.getSharedPreferences("choices", Context.MODE_PRIVATE)

    var allApps: Boolean
        get() = preferences.getBoolean("all", false)
        set(value) = preferences.edit().putBoolean("all", value).apply()

    var chosen: Set<String>
        get() = preferences.getStringSet("chosen", emptySet()).orEmpty().toSet()
        set(value) = preferences.edit().putStringSet("chosen", value).apply()

    fun forwards(app: String) = app != own && (allApps || app in chosen)
}
