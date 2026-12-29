package dev.tether.app

import android.app.AutomaticZenRule
import android.app.NotificationManager
import android.content.ComponentName
import android.content.Context
import android.net.Uri
import android.os.Build
import android.service.notification.Condition
import uniffi.tether_core.DndState

fun hasDndAccess(context: Context): Boolean =
    context.getSystemService(NotificationManager::class.java).isNotificationPolicyAccessGranted

class DndController(private val context: Context, private val changed: (DndState) -> Unit) {
    private val manager = context.getSystemService(NotificationManager::class.java)
    private val prefs = context.getSharedPreferences("dnd", Context.MODE_PRIVATE)
    private var allowed = false

    fun setAllowed(allow: Boolean) {
        val wasAllowed = allowed
        allowed = allow
        if (!allow && wasAllowed) {
            clearRule()
        }
        publish()
    }

    fun state(): DndState {
        if (!allowed || !manager.isNotificationPolicyAccessGranted) {
            return DndState(available = false, on = false, canTurnOff = false)
        }
        val active = isDndOn()
        val canTurnOff = if (!active) {
            false
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            isOwnRuleActive()
        } else {
            true
        }
        return DndState(available = true, on = active, canTurnOff = canTurnOff)
    }

    fun set(on: Boolean) {
        if (!allowed || !manager.isNotificationPolicyAccessGranted) {
            publish()
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            setWithRule(on)
        } else {
            setWithFilter(on)
        }
        publish()
    }

    fun publish() {
        changed(state())
    }

    private fun isDndOn(): Boolean {
        val filter = runCatching { manager.currentInterruptionFilter }
            .getOrDefault(NotificationManager.INTERRUPTION_FILTER_ALL)
        return filter != NotificationManager.INTERRUPTION_FILTER_ALL &&
            filter != NotificationManager.INTERRUPTION_FILTER_UNKNOWN
    }

    private fun setWithFilter(on: Boolean) {
        val target = if (on) {
            NotificationManager.INTERRUPTION_FILTER_PRIORITY
        } else {
            NotificationManager.INTERRUPTION_FILTER_ALL
        }
        try {
            manager.setInterruptionFilter(target)
        } catch (_: SecurityException) {
        }
    }

    private fun setWithRule(on: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
        if (on) {
            if (isDndOn() && !isOwnRuleActive()) return
            val ruleId = ensureRule() ?: return
            try {
                manager.setAutomaticZenRuleState(
                    ruleId,
                    Condition(CONDITION_URI, RULE_SUMMARY, Condition.STATE_TRUE),
                )
            } catch (_: SecurityException) {
            } catch (_: IllegalArgumentException) {
                prefs.edit().remove(KEY_RULE_ID).apply()
            }
        } else {
            if (!isOwnRuleActive()) return
            val ruleId = ruleId() ?: return
            try {
                manager.setAutomaticZenRuleState(
                    ruleId,
                    Condition(CONDITION_URI, RULE_SUMMARY, Condition.STATE_FALSE),
                )
            } catch (_: SecurityException) {
            } catch (_: IllegalArgumentException) {
                prefs.edit().remove(KEY_RULE_ID).apply()
            }
        }
    }

    private fun ensureRule(): String? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return null
        val existing = ruleId()
        if (existing != null) {
            val rule = try {
                manager.getAutomaticZenRule(existing)
            } catch (_: SecurityException) {
                null
            }
            if (rule != null && rule.isEnabled) return existing
            if (rule != null) {
                prefs.edit().remove(KEY_RULE_ID).apply()
                runCatching { manager.removeAutomaticZenRule(existing) }
            }
        }
        val matching = runCatching {
            manager.automaticZenRules.entries.firstOrNull { (_, rule) ->
                rule.name == RULE_NAME && rule.conditionId == CONDITION_URI && rule.isEnabled
            }?.key
        }.getOrNull()
        if (matching != null) {
            prefs.edit().putString(KEY_RULE_ID, matching).apply()
            return matching
        }
        val rule = AutomaticZenRule.Builder(RULE_NAME, CONDITION_URI)
            .setType(AutomaticZenRule.TYPE_OTHER)
            .setInterruptionFilter(NotificationManager.INTERRUPTION_FILTER_PRIORITY)
            .setEnabled(true)
            .setConfigurationActivity(ComponentName(context, MainActivity::class.java))
            .setTriggerDescription("Controlled from your paired PC")
            .setManualInvocationAllowed(true)
            .build()
        val created = try {
            manager.addAutomaticZenRule(rule)
        } catch (_: SecurityException) {
            null
        } catch (_: IllegalArgumentException) {
            null
        }
        if (created != null) {
            prefs.edit().putString(KEY_RULE_ID, created).apply()
        }
        return created
    }

    private fun isOwnRuleActive(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return false
        val id = ruleId() ?: return false
        return try {
            val rule = manager.getAutomaticZenRule(id)
            rule != null && rule.isEnabled && manager.getAutomaticZenRuleState(id) == Condition.STATE_TRUE
        } catch (_: SecurityException) {
            false
        } catch (_: IllegalArgumentException) {
            prefs.edit().remove(KEY_RULE_ID).apply()
            false
        }
    }

    private fun clearRule() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
        val id = ruleId() ?: return
        if (!manager.isNotificationPolicyAccessGranted) return
        try {
            manager.setAutomaticZenRuleState(
                id,
                Condition(CONDITION_URI, RULE_SUMMARY, Condition.STATE_FALSE),
            )
            manager.removeAutomaticZenRule(id)
        } catch (_: SecurityException) {
        } catch (_: IllegalArgumentException) {
        } finally {
            prefs.edit().remove(KEY_RULE_ID).apply()
        }
    }

    private fun ruleId(): String? = prefs.getString(KEY_RULE_ID, null)

    private companion object {
        const val KEY_RULE_ID = "rule_id"
        const val RULE_NAME = "Tether"
        const val RULE_SUMMARY = "Turned on by Tether"
        val CONDITION_URI: Uri = Uri.parse("tether://dnd")
    }
}
