package io.abbasi.daybook.mood.importer

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.abbasi.daybook.mood.MoodDao
import io.abbasi.daybook.mood.MoodSettings
import io.abbasi.daybook.mood.backup.lists
import kotlin.coroutines.cancellation.CancellationException
import kotlin.time.Clock
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime
import kotlinx.datetime.todayIn

/**
 * The import on the phone (MOOD_SPEC §5.6): a dry run that reads the tables and changes nothing, and [apply], which backs
 * up first and then writes everything in one transaction. Both plan from the tables as they are at that moment.
 */
class DaylioImporter(
    private val dao: MoodDao,
    /** Runs the block in one Room transaction (androidApp passes database.withTransaction). */
    private val inTransaction: suspend (suspend () -> Unit) -> Unit,
    private val settings: MoodSettings,
    private val clock: Clock = Clock.System,
    private val zone: () -> TimeZone = { TimeZone.currentSystemDefault() },
) {
    /**
     * The dry run changes no rows. One exception, in the settings: when the export is already in (nothing new) but the
     * settings never recorded it, because the app stopped between [apply]'s transaction and its settings write, they're
     * caught up here, since "Nothing new" offers no button to do it. Mood is switched on only if that import never was.
     */
    suspend fun dryRun(files: DaylioFiles, removeDaybook: Boolean = true): ImportPlan {
        val plan = plan(files, removeDaybook)
        if (plan.nothingNew && plan.settingsBehind) {
            val prefs = settings.prefs.first()
            settings.replace(plan.prefs.copy(enabled = prefs.enabled || prefs.daylioImportedAt == null))
        }
        return plan
    }

    /**
     * Backs up first: [backUp] must come back true (a 200, or a phone with nothing to back up), or nothing changes and
     * this returns null. Then every write in one transaction, and only after it the mood settings (mood on, and which
     * export this was).
     */
    suspend fun apply(files: DaylioFiles, removeDaybook: Boolean, backUp: suspend () -> Boolean): ImportPlan? {
        if (!backUp()) return null
        var done: ImportPlan? = null
        inTransaction {
            val plan = plan(files, removeDaybook)
            plan.deleteEntries.inChunks { dao.deleteEntries(it) }
            with(plan.writes) {
                dao.upsertMoods(moods)
                dao.upsertGroups(groups)
                dao.upsertActivities(activities)
                dao.upsertScales(scales)
                dao.upsertGoals(goals)
                dao.upsertEntries(entries)
            }
            plan.deleteActivities.inChunks { dao.deleteActivities(it) }
            plan.deleteGroups.inChunks { dao.deleteGroups(it) }
            done = plan
        }
        val plan = checkNotNull(done)
        settings.replace(plan.prefs)
        return plan
    }

    private suspend fun plan(files: DaylioFiles, removeDaybook: Boolean): ImportPlan {
        val now = clock.now()
        val zone = zone()
        val prefs = settings.prefs.first()
        val phone = dao.lists()
        return withContext(Dispatchers.Default) {
            val export = daylioExport(files, now.toEpochMilliseconds(), zone)
            planImport(phone, prefs, export, now.toLocalDateTime(zone).date, now.toEpochMilliseconds(), zone, removeDaybook)
        }
    }
}

/** Deletes by uid, 500 at a time: SQLite caps the variables in one statement. */
internal suspend fun Set<String>.inChunks(delete: suspend (List<String>) -> Unit) = chunked(500).forEach { delete(it) }

/** One picked file as the platform read it: a CSV's bytes, or a `.daylio` zip's `backup.daylio` text ("" if it had none). */
class PickedFile(val name: String, val csv: ByteArray? = null, val backup: String? = null)

/** The CSV and at most one `.daylio`, told apart by their contents (§5.6). */
fun daylioFiles(picked: List<PickedFile>): DaylioFiles {
    val csvs = picked.filter { it.csv != null }
    val backups = picked.filter { it.backup != null }
    return when {
        csvs.isEmpty() -> throw DaylioRefused("Pick the Daylio CSV export too. The .daylio adds to it but can't stand in for it.")
        csvs.size > 1 -> throw DaylioRefused("Pick one CSV export, and the .daylio if you like.")
        backups.size > 1 -> throw DaylioRefused("Pick one .daylio backup, with the CSV export.")
        else -> DaylioFiles(csvs.single().csv!!, backups.singleOrNull()?.backup, csvs.single().name)
    }
}

/** What the import sheet shows. */
sealed interface ImportScreen {
    data object Reading : ImportScreen
    data class Refused(val line: String) : ImportScreen
    data class Ready(
        val files: DaylioFiles,
        val plan: ImportPlan,
        /** The "Remove them" box, ticked by default. */
        val remove: Boolean = true,
        val applying: Boolean = false,
        val error: String? = null,
    ) : ImportScreen

    /** The result stays on screen until it's dismissed. */
    data class Done(val title: String, val line: String) : ImportScreen
}

/**
 * Settings → Mood → "Bring in Daylio history": picked files, the dry run, confirm, apply, result. [backUp] uploads to the
 * home server and says whether it got a 200 (or there was nothing to back up).
 */
class DaylioImportViewModel(private val importer: DaylioImporter, private val backUp: suspend () -> Boolean) : ViewModel() {
    var screen: ImportScreen? by mutableStateOf(null)
        private set

    /** The platform's picker came back; [read] reads the files off the main thread. */
    fun pick(read: suspend () -> List<PickedFile>) {
        screen = ImportScreen.Reading
        viewModelScope.launch {
            screen = try {
                val files = daylioFiles(read())
                ImportScreen.Ready(files, importer.dryRun(files))
            } catch (e: CancellationException) {
                throw e
            } catch (e: DaylioRefused) {
                ImportScreen.Refused(e.message.orEmpty())
            } catch (e: Exception) {
                ImportScreen.Refused("Couldn't read those files.")
            }
        }
    }

    /** The box changes what the import takes, so the dry run's counts are worked out again. */
    fun setRemove(remove: Boolean) {
        val ready = screen as? ImportScreen.Ready ?: return
        if (ready.applying) return
        screen = ready.copy(remove = remove)
        viewModelScope.launch {
            val plan = runCatching { importer.dryRun(ready.files, remove) }.getOrNull() ?: return@launch
            (screen as? ImportScreen.Ready)?.takeIf { it.remove == remove && !it.applying }?.let { screen = it.copy(plan = plan) }
        }
    }

    fun bringIn() {
        val ready = screen as? ImportScreen.Ready ?: return
        if (ready.applying || ready.plan.nothingNew) return
        screen = ready.copy(applying = true, error = null)
        viewModelScope.launch {
            screen = try {
                val plan = importer.apply(ready.files, ready.remove, backUp)
                if (plan == null) ready.copy(error = "Can't reach the home server, so nothing was changed.")
                else Clock.System.todayIn(TimeZone.currentSystemDefault()).let { today -> ImportScreen.Done(importDoneTitle(plan, today), importDone(plan, today)) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: DaylioRefused) {
                ImportScreen.Refused(e.message.orEmpty())
            } catch (e: Exception) {
                ready.copy(error = "Couldn't bring it in, so nothing was changed. Try again.")
            }
        }
    }

    fun dismiss() {
        if ((screen as? ImportScreen.Ready)?.applying != true) screen = null
    }
}
