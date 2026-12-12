package org.myfastingapp.app

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import androidx.core.content.getSystemService
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import org.myfastingapp.app.backup.HomeBackup
import org.myfastingapp.app.widget.MoodWidgetProvider

class MyFastingAppApplication : Application() {
    val container: MyFastingAppContainer by lazy { MyFastingAppContainer(this) }

    override fun onCreate() {
        super.onCreate()
        createNotificationChannels()
        // Home-server backup: once a day, and a few seconds after any change (from the app, the widget or a notification).
        HomeBackup.scheduleDaily(this)
        container.homeBackup.watchChanges(CoroutineScope(SupervisorJob() + Dispatchers.Default))
        // The mood widget: listed only where mood shows, and redrawn after every mood change.
        MoodWidgetProvider.watch(this, CoroutineScope(SupervisorJob() + Dispatchers.Default))
    }

    private fun createNotificationChannels() {
        val manager = getSystemService<NotificationManager>() ?: return
        // Default, not low: Pixel keeps silent (low) notifications' icons out of the status bar. Only high pops up.
        val progressChannel = NotificationChannel(
            FASTING_PROGRESS_CHANNEL_ID,
            getString(R.string.notification_channel_status),
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            description = getString(R.string.notification_channel_status_description)
            setSound(null, null)
            enableVibration(false)
            enableLights(false)
            setShowBadge(false)
        }
        // Sound and vibration are fixed once the channel exists on a phone; changing them means a new channel id.
        val remindersChannel = NotificationChannel(
            GENTLE_REMINDERS_CHANNEL_ID,
            getString(R.string.notification_channel_reminders),
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            description = getString(R.string.notification_channel_reminders_description)
            // Gentle: one short buzz and no sound. Someone who wants a sound can turn it on in system settings.
            setSound(null, null)
            enableVibration(true)
            vibrationPattern = longArrayOf(0, 120)
        }
        manager.createNotificationChannels(listOf(progressChannel, remindersChannel))
        // The milestone channel from before M2b and the low-importance Live Update channel from before M2e; deleting one
        // also clears anything it still shows.
        manager.deleteNotificationChannel("fasting_alerts")
        manager.deleteNotificationChannel("fasting_status")
    }

    companion object {
        const val FASTING_PROGRESS_CHANNEL_ID = "fasting_progress"
        const val GENTLE_REMINDERS_CHANNEL_ID = "gentle_reminders"
    }
}
