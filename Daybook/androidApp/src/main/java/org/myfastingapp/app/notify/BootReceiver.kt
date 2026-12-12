package org.myfastingapp.app.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.widget.MyFastingAppWidgetProvider

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        // After a reboot, an in-place update or a clock or time zone change, put the alarms, the fasting card and the widget back.
        if (intent.action !in ACTIONS) return
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                val app = context.applicationContext as MyFastingAppApplication
                app.container.repository.repairActivePlanTarget()
                val active = app.container.repository.activeSession.first()
                val settings = app.container.settingsStore.settings.first()
                if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) app.container.reminderScheduler.cancelLegacyAlarms()
                app.container.reminderScheduler.schedule(active, settings)
                MyFastingAppWidgetProvider.redraw(context)
            } finally {
                pending.finish()
            }
        }
    }

    private companion object {
        val ACTIONS = setOf(
            Intent.ACTION_BOOT_COMPLETED,
            Intent.ACTION_MY_PACKAGE_REPLACED,
            Intent.ACTION_TIME_CHANGED,
            Intent.ACTION_TIMEZONE_CHANGED,
        )
    }
}
