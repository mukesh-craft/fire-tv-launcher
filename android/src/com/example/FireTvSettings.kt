package com.example.firetvlauncher

import android.app.Activity
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import android.widget.Toast

internal object FireTvSettings {
    const val PREFS = "launcher"
    const val REDUCE_TRANSPARENCY = "reduce_transparency"
    const val CLOCK_24H = "clock_24h"
    const val HIDDEN_APPS = "hidden"

    private fun start(activity: Activity, intent: Intent): Boolean = try {
        activity.startActivity(intent)
        true
    } catch (_: ActivityNotFoundException) {
        false
    } catch (_: SecurityException) {
        false
    }

    fun open(activity: Activity, action: String? = null, section: String? = null) {
        if (action != null && start(activity, Intent(action))) return
        val fireTv = Intent().setComponent(
            ComponentName("com.amazon.tv.launcher", "com.amazon.tv.launcher.ui.MainSettingsActivity")
        )
        if (start(activity, fireTv) || start(activity, Intent(Settings.ACTION_SETTINGS))) {
            if (section != null) notify(activity, "In system settings, choose $section if available")
        } else {
            notify(activity, "System settings are unavailable on this device")
        }
    }

    enum class DndState { ON, OFF, UNAVAILABLE }

    fun dndState(context: Context): DndState {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return DndState.UNAVAILABLE
        return try {
            when (notifications(context).currentInterruptionFilter) {
                NotificationManager.INTERRUPTION_FILTER_ALL -> DndState.OFF
                NotificationManager.INTERRUPTION_FILTER_UNKNOWN -> DndState.UNAVAILABLE
                else -> DndState.ON
            }
        } catch (e: SecurityException) {
            android.util.Log.w("FireTvLauncher", "Unable to read Do Not Disturb status", e)
            DndState.UNAVAILABLE
        }
    }

    fun toggleDnd(activity: Activity) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
            notify(activity, "Do Not Disturb is unavailable on this device")
            return
        }
        val manager = notifications(activity)
        try {
            if (!manager.isNotificationPolicyAccessGranted) {
                open(activity, Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS, "Do Not Disturb access")
                return
            }
            val filter = manager.currentInterruptionFilter
            if (filter == NotificationManager.INTERRUPTION_FILTER_UNKNOWN) {
                notify(activity, "Do Not Disturb status is unavailable")
                return
            }
            manager.setInterruptionFilter(
                if (filter == NotificationManager.INTERRUPTION_FILTER_ALL) {
                    NotificationManager.INTERRUPTION_FILTER_NONE
                } else NotificationManager.INTERRUPTION_FILTER_ALL
            )
        } catch (_: SecurityException) {
            notify(activity, "Do Not Disturb is unavailable on this device")
        }
    }

    private fun notifications(context: Context) =
        context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    private fun notify(context: Context, message: String) =
        Toast.makeText(context, message, Toast.LENGTH_SHORT).show()
}
