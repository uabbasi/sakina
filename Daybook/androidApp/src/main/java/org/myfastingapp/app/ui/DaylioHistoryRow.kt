package org.myfastingapp.app.ui

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.room.withTransaction
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.importer.DaylioImportRow
import io.abbasi.daybook.mood.importer.DaylioImportViewModel
import io.abbasi.daybook.mood.importer.DaylioImporter
import io.abbasi.daybook.mood.importer.readDaylioPick
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.backup.UploadResult

/**
 * Settings → Mood → "Bring in Daylio history" on Android (MOOD_SPEC §5.6): the system picker, several files at once, so
 * the CSV and the .daylio come together; files in Google Drive come through it too. The import backs up to the home
 * server first, as Bring back does: a 200, or a phone with nothing to back up yet.
 */
@Composable
internal fun DaylioHistoryRow(prefs: MoodPrefs) {
    val context = LocalContext.current
    val model: DaylioImportViewModel = viewModel {
        val container = (context.applicationContext as MyFastingAppApplication).container
        val database = container.database
        DaylioImportViewModel(DaylioImporter(database.moodDao(), { block -> database.withTransaction { block() } }, container.moodSettings)) {
            container.homeBackup.upload(manual = true).let { it == null || it is UploadResult.Saved }
        }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) {
            model.pick {
                withContext(Dispatchers.IO) {
                    uris.map { uri -> checkNotNull(context.contentResolver.openInputStream(uri)).use { readDaylioPick(context.displayName(uri), it) } }
                }
            }
        }
    }
    DaylioImportRow(model, prefs, onPick = { picker.launch(arrayOf("*/*")) })
}

private fun Context.displayName(uri: Uri): String =
    contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        ?: uri.lastPathSegment.orEmpty()
