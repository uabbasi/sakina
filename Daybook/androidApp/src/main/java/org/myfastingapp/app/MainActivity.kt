package org.myfastingapp.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.remember
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.mood.ui.MoodSheet
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import org.myfastingapp.app.ui.MyFastingApp
import org.myfastingapp.app.ui.MyFastingAppViewModel
import org.myfastingapp.app.widget.MoodWidgetProvider

class MainActivity : ComponentActivity() {
    private var refreshExternalSurfaces: (() -> Unit)? = null
    private var checkBackupOffer: (() -> Unit)? = null
    /** The mood widget's tap, as the sheet to open; the app clears it once shown. */
    private val moodTap = MutableStateFlow<MoodSheet?>(null)
    private val notificationPermissionLauncher = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) refreshExternalSurfaces?.invoke()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Draw behind the system bars so the Today header photo runs to the top edge.
        enableEdgeToEdge(statusBarStyle = SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT))
        val container = (application as MyFastingAppApplication).container
        val tapped = savedInstanceState == null && MoodWidgetProvider.tapOf(intent) != null
        if (tapped) takeMoodTap(intent)
        setContent {
            val viewModel: MyFastingAppViewModel = viewModel(
                factory = MyFastingAppViewModel.factory(
                    application = application as MyFastingAppApplication,
                    repository = container.repository,
                    settingsStore = container.settingsStore,
                    reminderScheduler = container.reminderScheduler,
                    homeBackup = container.homeBackup,
                ),
            )
            // Every install gets the default moods (MOOD_SPEC §4.1); the screens show mood only where it's allowed.
            val moodViewModel: MoodViewModel = viewModel { MoodViewModel(container.moodRepository, container.moodSettings) }
            refreshExternalSurfaces = viewModel::refreshExternalSurfaces
            checkBackupOffer = viewModel::checkBackupOffer
            MyFastingApp(
                viewModel, moodViewModel,
                isDevBuild = packageName.endsWith(".dev"),
                backupLogin = remember { container.homeBackup.state.map { it.login.orEmpty() } },
                moodTap = moodTap,
                openOnMood = tapped,
            )
        }
        requestNotificationPermissionIfNeeded()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        takeMoodTap(intent)
    }

    private fun takeMoodTap(intent: Intent?) {
        val tap = MoodWidgetProvider.tapOf(intent) ?: return
        val repository = (application as MyFastingAppApplication).container.moodRepository
        lifecycleScope.launch { moodTap.value = MoodWidgetProvider.sheetFor(tap, repository) }
    }

    // Coming back to the app reposts the fasting card, even one swiped away, and considers the Bring back sheet.
    override fun onResume() {
        super.onResume()
        refreshExternalSurfaces?.invoke()
        checkBackupOffer?.invoke()
    }

    override fun onDestroy() {
        refreshExternalSurfaces = null
        checkBackupOffer = null
        super.onDestroy()
    }

    private fun requestNotificationPermissionIfNeeded() {
        val granted = ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        if (!granted) {
            notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
}
