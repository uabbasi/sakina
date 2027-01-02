package org.myfastingapp.app.backup

import android.content.Context
import android.util.Log
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import io.abbasi.daybook.mood.MoodDao
import io.abbasi.daybook.mood.MoodRepository
import io.abbasi.daybook.mood.MoodSettings
import io.abbasi.daybook.mood.backup.MoodBackup
import io.abbasi.daybook.mood.backup.MoodMerge
import io.abbasi.daybook.mood.backup.bringBack
import io.abbasi.daybook.mood.backup.lists
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.jsonObject
import org.myfastingapp.app.BuildConfig
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.data.FastRepository
import org.myfastingapp.app.data.SettingsStore
import java.io.File
import java.util.concurrent.TimeUnit

private val Context.backupStore by preferencesDataStore("daybook_backup")

/**
 * Backs this phone up to the home server and brings backups back ("Data safety & recovery" in FAMILY_PLAN.md).
 * The rules themselves are plain functions in BackupRules.kt and BringBack.kt, and for mood in shared's
 * MoodBackup.kt and MoodBringBack.kt (MOOD_SPEC §4.3–4.4); this is where they meet Android.
 */
class HomeBackup(
    private val context: Context,
    private val repository: FastRepository,
    private val settingsStore: SettingsStore,
    private val codec: BackupCodec,
    private val mood: MoodRepository,
    private val moodDao: MoodDao,
    private val moodSettings: MoodSettings,
) {
    private val store = context.backupStore
    val configured: Boolean
        get() = BuildConfig.DAYBOOK_BACKUP_ORIGIN.isNotBlank() ||
            (context.packageName.endsWith(".dev") && File(context.filesDir, "backup-url").isFile)


    /** The copy [download] last fetched and its install, when that file names no platform: a file from elsewhere. */
    @Volatile private var fromElsewhere: Pair<ImportedBackup, String>? = null
    // Best-effort scope for fire-and-forget post-import cleanup calls.
    private val cleanupScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    val state: Flow<BackupState> = store.data.map { it.backupState() }.distinctUntilChanged()

    /** This install's ID, read from its file. */
    suspend fun installId(): String = withContext(Dispatchers.IO) { InstallId.read(context.noBackupFilesDir) }

    /**
     * Uploads a full snapshot, mood included (schema 4). Null when there was nothing to send: the phone has no fasts,
     * weigh-ins or mood entries (never uploaded), or, unless [manual], a 409 stopped automatic uploads.
     */
    suspend fun upload(manual: Boolean = false): UploadResult? = withContext(Dispatchers.IO) {
        if (!configured) return@withContext null
        val id = installId()
        if (!manual && store.data.first().backupState().uploadsStopped(id)) return@withContext null
        val snapshotAt = System.currentTimeMillis()
        val sessions = repository.allSessionsSnapshot()
        val weights = repository.allWeightsSnapshot()
        val moodLists = moodDao.lists()
        if (sessions.isEmpty() && weights.isEmpty() && moodLists.entries.isEmpty()) return@withContext null
        val json = codec.encode(settingsStore.settings.first(), sessions, weights, snapshotAt, MoodBackup(moodLists, moodSettings.prefs.first()))
        val result = client().upload(id, json)
        store.edit { it.put(it.backupState().after(result, id, snapshotAt, it[LAST_CHANGE_AT])) }
        result
    }

    /** The Bring back sheet, if this launch or return should show it (rule 3). */
    suspend fun offer(): BackupOffer? = withContext(Dispatchers.IO) {
        if (!configured) return@withContext null
        considerOffer(store.data.first().backupState(), installId(), isEmpty(), System.currentTimeMillis(), PLATFORM, ::list) { answer() }
    }

    /** Settings → Restore: every install under this login. Throws with the line to show when there's no listing. */
    suspend fun restoreList(): BackupOffer = withContext(Dispatchers.IO) {
        val listing = client().list()
        BackupOffer(listing.login, installId(), listing.installs, preselected = null, fullList = true)
    }

    suspend fun download(pick: CopyPick): ImportedBackup = withContext(Dispatchers.IO) {
        val raw = client().download(pick.install, pick.name)
        codec.decode(raw).also { copy ->
            val platform = Json.parseToJsonElement(raw).jsonObject["platform"]
            fromElsewhere = if (platform == null || platform is JsonNull) copy to pick.install else null
        }
    }

    /**
     * Backs up first (a 200, or nothing changes), then merges [copy] in: fasts, weigh-ins and mood in one transaction,
     * then the settings. Null if the backup failed.
     */
    suspend fun bringBack(copy: ImportedBackup): BringBackResult? {
        val elsewhere = fromElsewhere?.takeIf { it.first === copy }?.second
        var result: BringBackResult? = null
        afterBackup(!isEmpty(), upload = { upload(manual = true) is UploadResult.Saved }) {
            val prefs = moodSettings.prefs.first()
            var merged: MoodMerge? = null
            val fasts = repository.bringBack(copy) { merged = moodDao.bringBack(copy.mood, prefs) }
            val m = checkNotNull(merged)
            if (m.prefs != prefs) moodSettings.replace(m.prefs)
            result = fasts.copy(
                addedMoodEntries = m.addedEntries, updatedMoodEntries = m.updatedEntries, addedActivities = m.addedActivities,
                addedActivityGroups = m.addedActivityGroups, removedStarters = m.deletedActivities.size,
            )
            answer()
        }
        if (result != null && elsewhere != null) {
            fromElsewhere = null
            moveAside(elsewhere)
        }
        return result
    }

    /**
     * A file from elsewhere that has been brought back leaves Restore: the server moves its folder aside and keeps it.
     * Off Bring back's path and best effort: if it fails the row just stays, and bringing it back again changes nothing.
     */
    private fun moveAside(install: String) {
        cleanupScope.launch {
            runCatching { client(archiving = true).archive(install) }
                .onSuccess { if (it != 200) Log.w(TAG, "the home server answered $it to moving $install out of Restore") }
                .onFailure { Log.w(TAG, "couldn't move $install out of Restore", it) }
        }
    }

    /** Delete local data (rule 7): back up and get a 200, then start a new install, then wipe. False if the backup failed. */
    suspend fun deleteLocalData(): Boolean =
        afterBackup(!isEmpty(), upload = { upload(manual = true) is UploadResult.Saved }) {
            withContext(Dispatchers.IO) { InstallId.renew(context.noBackupFilesDir) }
            // Fasts, weigh-ins and mood in one transaction; then the settings store, mood's keys included.
            repository.deleteAllLocalData(alsoInTransaction = { mood.deleteAll() })
        }

    /** Bring back or Not now: this install has settled the question. */
    suspend fun answer(notNow: Boolean = false) {
        val id = installId()
        store.edit {
            it[OFFER_ANSWERED_FOR] = id
            if (notNow) it[NOT_NOW_AT] = System.currentTimeMillis()
        }
    }

    /** From now until the process ends, every change to fasts, weigh-ins, mood or settings is uploaded a few seconds later. */
    fun watchChanges(scope: CoroutineScope) {
        val moodRows = combine(listOf(mood.moods, mood.groups, mood.activities, mood.scales, mood.goals, moodSettings.prefs)) { it.toList() }
        scope.launch {
            combine(repository.sessions, repository.weights, settingsStore.settings, mood.entries, moodRows) { sessions, weights, settings, entries, rows ->
                (sessions.isEmpty() && weights.isEmpty() && entries.isEmpty()) to listOf(sessions, weights, settings, entries, rows)
            }
                .distinctUntilChanged()
                .drop(1) // what was there at launch
                .collect { (empty, _) ->
                    // A failed write here must not end the watcher or crash the app: the next change or the daily job tries again.
                    try {
                        onChange(empty)
                    } catch (e: Exception) {
                        if (e is CancellationException) throw e
                    }
                }
        }
    }

    private suspend fun onChange(empty: Boolean) {
        val id = installId()
        val now = System.currentTimeMillis()
        store.edit {
            it[LAST_CHANGE_AT] = now
            // An empty phone never uploads, so it has nothing unsent either.
            it.put(if (empty) it.backupState().copy(unsentSince = null) else it.backupState().changed(id, now))
        }
        if (empty) return
        WorkManager.getInstance(context).enqueueUniqueWork(
            CHANGE_WORK,
            ExistingWorkPolicy.REPLACE, // a burst of edits becomes one upload
            OneTimeWorkRequestBuilder<HomeBackupWorker>()
                .setInitialDelay(5, TimeUnit.SECONDS)
                .setConstraints(NETWORK)
                .build(),
        )
    }

    /** No fasts, weigh-ins or mood entries (MOOD_SPEC §4.4: rule 3(b), uploads, backing up first). */
    private suspend fun isEmpty() =
        repository.allSessionsSnapshot().isEmpty() && repository.allWeightsSnapshot().isEmpty() && moodDao.entryCount() == 0

    private fun list(): BackupListing? = runCatching { client().list() }.getOrNull()

    private fun client(archiving: Boolean = false): TailnetBackup {
        // .dev only: files/backup-url holds a test receiver's URL (reached through `adb reverse`) and, on an optional
        // second line, the login to send in place of the one `tailscale serve` adds. Release never reads the file,
        // and its network config allows no cleartext.
        val dev = context.packageName.endsWith(".dev")
        val lines = if (dev) runCatching { File(context.filesDir, "backup-url").readLines() }.getOrNull() else null
        val url = lines?.firstOrNull()?.trim()?.ifEmpty { null } ?: BuildConfig.DAYBOOK_BACKUP_ORIGIN
        // A .dev build's uploads always go to sandbox/. Its archive request goes without it only to a test receiver,
        // so the emulator can check the row leaving Restore; the backup server refuses a .dev build's.
        val sandbox = dev && !(archiving && url != BuildConfig.DAYBOOK_BACKUP_ORIGIN)
        return TailnetBackup(url, sandbox = sandbox, testLogin = lines?.getOrNull(1)?.trim()?.ifEmpty { null })
    }

    companion object {
        const val PLATFORM = "android"
        private const val TAG = "HomeBackup"
        private const val CHANGE_WORK = "home_backup_change"
        private const val DAILY_WORK = "home_backup_daily"
        private val NETWORK = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

        /** The daily upload; KEEP, so calling it at every launch doesn't move it. */
        fun scheduleDaily(context: Context) {
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(
                DAILY_WORK,
                ExistingPeriodicWorkPolicy.KEEP,
                PeriodicWorkRequestBuilder<HomeBackupWorker>(1, TimeUnit.DAYS).setConstraints(NETWORK).build(),
            )
        }

        private val INSTALL = stringPreferencesKey("install")
        private val OK_AT = longPreferencesKey("ok_at")
        private val LOGIN = stringPreferencesKey("login")
        private val PROBLEM = stringPreferencesKey("problem")
        private val PROBLEM_A = stringPreferencesKey("problem_a")
        private val PROBLEM_B = stringPreferencesKey("problem_b")
        private val UNSENT_SINCE = longPreferencesKey("unsent_since")
        private val LAST_CHANGE_AT = longPreferencesKey("last_change_at")
        private val OFFER_ANSWERED_FOR = stringPreferencesKey("offer_answered_for")
        private val NOT_NOW_AT = longPreferencesKey("not_now_at")

        private fun Preferences.backupState() = BackupState(
            install = this[INSTALL],
            okAt = this[OK_AT],
            login = this[LOGIN],
            problem = when (this[PROBLEM]) {
                "wrong_login" -> BackupProblem.WrongLogin(this[PROBLEM_A].orEmpty(), this[PROBLEM_B].orEmpty())
                "not_enrolled" -> BackupProblem.NotEnrolled(this[PROBLEM_A].orEmpty())
                "server" -> BackupProblem.Server
                "unreachable" -> BackupProblem.Unreachable
                "refused" -> BackupProblem.Refused(this[PROBLEM_A].orEmpty())
                else -> null
            },
            unsentSince = this[UNSENT_SINCE],
            offerAnsweredFor = this[OFFER_ANSWERED_FOR],
            notNowAt = this[NOT_NOW_AT],
        )

        private fun MutablePreferences.put(state: BackupState) {
            fun <T> keep(key: Preferences.Key<T>, value: T?) {
                if (value == null) remove(key) else this[key] = value
            }
            keep(INSTALL, state.install)
            keep(OK_AT, state.okAt)
            keep(LOGIN, state.login)
            val (kind, a, b) = when (val p = state.problem) {
                is BackupProblem.WrongLogin -> Triple("wrong_login", p.boundTo, p.login)
                is BackupProblem.NotEnrolled -> Triple("not_enrolled", p.login, null)
                BackupProblem.Server -> Triple("server", null, null)
                BackupProblem.Unreachable -> Triple("unreachable", null, null)
                is BackupProblem.Refused -> Triple("refused", p.detail, null)
                null -> Triple(null, null, null)
            }
            keep(PROBLEM, kind)
            keep(PROBLEM_A, a)
            keep(PROBLEM_B, b)
            keep(UNSENT_SINCE, state.unsentSince)
            keep(OFFER_ANSWERED_FOR, state.offerAnsweredFor)
            keep(NOT_NOW_AT, state.notNowAt)
        }
    }
}

/** The upload after a change and the daily one. No connection: up to 3 tries per trigger. */
class HomeBackupWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result =
        when ((applicationContext as MyFastingAppApplication).container.homeBackup.upload()) {
            UploadResult.Unreachable -> if (runAttemptCount < 3) Result.retry() else Result.failure()
            else -> Result.success()
        }
}
