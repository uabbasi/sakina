package org.myfastingapp.app.data

import io.abbasi.daybook.mood.backup.MoodBackup
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.first
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.backup.BringBackResult
import org.myfastingapp.app.backup.ImportedBackup
import org.myfastingapp.app.backup.bringBack as merge
import org.myfastingapp.app.domain.FastPlan
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.MAX_WEIGHT_KG
import org.myfastingapp.app.domain.MIN_WEIGHT_KG
import org.myfastingapp.app.domain.userCheck
import org.myfastingapp.app.domain.userRequire
import org.myfastingapp.app.domain.MIN_SAVED_FAST_MILLIS
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry

/** What ending the running fast did: [running] is the fast as it was, [saved] false if it was too short to keep. */
data class EndedFast(val running: FastSession, val saved: Boolean)

class FastRepository(
    private val dao: FastSessionDao,
    private val weightDao: WeightEntryDao,
    private val settingsStore: SettingsStore,
    private val backupCodec: BackupCodec,
    /** Mood's rows and settings for an export (schema 4); none by default. */
    private val moodSnapshot: suspend () -> MoodBackup = { MoodBackup() },
    /** Runs a block in one database transaction (Room's withTransaction). */
    private val inTransaction: suspend (suspend () -> Unit) -> Unit,
) {
    val sessions: Flow<List<FastSession>> = dao.observeAll()
        .map { rows -> rows.map { it.toDomain() } }
        .distinctUntilChanged()
    val activeSession: Flow<FastSession?> = dao.observeActive()
        .map { it?.toDomain() }
        .distinctUntilChanged()
    val weights: Flow<List<WeightEntry>> = weightDao.observeAll()
        .map { rows -> rows.map { it.toDomain() } }
        .distinctUntilChanged()

    suspend fun startFast(plan: FastPlan, nowEpochMillis: Long = System.currentTimeMillis()): Long {
        userCheck(dao.activeCount() == 0) { "A fast is already active." }
        val session = FastSessionEntity(
            planId = plan.id,
            planName = plan.name,
            targetSeconds = plan.fastingMinutes * 60L,
            startEpochMillis = nowEpochMillis,
            endEpochMillis = null,
            createdEpochMillis = nowEpochMillis,
            updatedEpochMillis = nowEpochMillis,
        )
        return dao.insert(session)
    }

    /**
     * Ends the running fast. One under [MIN_SAVED_FAST_MILLIS] is deleted instead of saved, so the returned
     * [EndedFast.running] is its only copy: keep it for [resumeFast].
     */
    suspend fun endActiveFast(nowEpochMillis: Long = System.currentTimeMillis()): EndedFast? {
        val active = dao.getActive() ?: return null
        val saved = nowEpochMillis - active.startEpochMillis >= MIN_SAVED_FAST_MILLIS
        if (saved) {
            dao.update(active.copy(endEpochMillis = nowEpochMillis, updatedEpochMillis = nowEpochMillis))
        } else {
            dao.deleteById(active.id)
        }
        return EndedFast(active.toDomain(), saved)
    }

    /** Undo for [endActiveFast]: [running] runs again with its id and start, unless a fast has started since. */
    suspend fun resumeFast(running: FastSession, nowEpochMillis: Long = System.currentTimeMillis()) {
        userRequire(dao.overlappingCount(running.startEpochMillis, Long.MAX_VALUE, running.id) == 0) {
            "Another fast has started since."
        }
        val row = running.toEntity().copy(endEpochMillis = null, updatedEpochMillis = nowEpochMillis)
        if (dao.getById(running.id) == null) dao.insert(row) else dao.update(row)
    }

    suspend fun editFast(
        id: Long,
        startEpochMillis: Long,
        endEpochMillis: Long,
        nowEpochMillis: Long = System.currentTimeMillis(),
    ) {
        userRequire(endEpochMillis > startEpochMillis) { "End time must be after start time." }
        val current = dao.getById(id) ?: return
        val isActive = current.endEpochMillis == null
        val targetSeconds = ((endEpochMillis - startEpochMillis) / 1_000L).coerceAtLeast(1L)
        userRequire(targetSeconds >= 30 * 60L) { "Fast target must be at least 30 minutes." }
        userRequire(startEpochMillis <= nowEpochMillis) { "Start time cannot be in the future." }
        userRequire(isActive || endEpochMillis <= nowEpochMillis + 60_000L) { "Finished fasts cannot end in the future." }
        userRequire(isActive || endEpochMillis - startEpochMillis >= MIN_SAVED_FAST_MILLIS) { "Fasts under 10h aren't saved. Check the times." }
        val overlapEnd = if (isActive) Long.MAX_VALUE else endEpochMillis
        userRequire(dao.overlappingCount(startEpochMillis, overlapEnd, id) == 0) {
            "This session overlaps another fast."
        }
        val builtInTargetSeconds = FastPlans.builtInById(current.planId)?.fastingMinutes?.times(60L)
        val activeTargetChanged = isActive && targetSeconds != (builtInTargetSeconds ?: current.targetSeconds)
        dao.update(
            current.copy(
                planId = if (activeTargetChanged) FastPlans.CUSTOM_ID else current.planId,
                planName = if (activeTargetChanged) "Custom" else FastPlans.builtInById(current.planId)?.name ?: current.planName,
                targetSeconds = if (isActive) targetSeconds else current.targetSeconds,
                startEpochMillis = startEpochMillis,
                endEpochMillis = if (isActive) null else endEpochMillis,
                updatedEpochMillis = nowEpochMillis,
            ),
        )
    }

    /** Moves the running fast (if any) onto [plan], keeping its start time. */
    suspend fun changeActivePlan(plan: FastPlan, nowEpochMillis: Long = System.currentTimeMillis()) {
        val active = dao.getActive() ?: return
        dao.update(
            active.copy(
                planId = plan.id,
                planName = plan.name,
                targetSeconds = plan.fastingMinutes * 60L,
                updatedEpochMillis = nowEpochMillis,
            ),
        )
    }

    suspend fun repairActivePlanTarget(nowEpochMillis: Long = System.currentTimeMillis()) {
        val active = dao.getActive() ?: return
        val plan = FastPlans.builtInById(active.planId) ?: return
        val targetSeconds = plan.fastingMinutes * 60L
        if (active.targetSeconds == targetSeconds && active.planName == plan.name) return
        dao.update(
            active.copy(
                planName = plan.name,
                targetSeconds = targetSeconds,
                updatedEpochMillis = nowEpochMillis,
            ),
        )
    }

    suspend fun addCompletedFast(
        planName: String,
        targetSeconds: Long,
        startEpochMillis: Long,
        endEpochMillis: Long,
        nowEpochMillis: Long = System.currentTimeMillis(),
    ): Long {
        userRequire(endEpochMillis > startEpochMillis) { "End time must be after start time." }
        userRequire(endEpochMillis - startEpochMillis >= MIN_SAVED_FAST_MILLIS) { "Fasts under 10h aren't saved. Check the times." }
        userRequire(targetSeconds >= 30 * 60L) { "Fast target must be at least 30 minutes." }
        userRequire(targetSeconds <= FastPlans.MAX_TARGET_SECONDS) { "Fast target can be at most 7 days." }
        userRequire(endEpochMillis <= nowEpochMillis + 60_000L) { "Finished fasts cannot end in the future." }
        userRequire(dao.overlappingCount(startEpochMillis, endEpochMillis) == 0) {
            "This session overlaps another fast."
        }
        return dao.insert(
            FastSessionEntity(
                planId = "manual",
                planName = planName.ifBlank { "Manual fast" },
                targetSeconds = targetSeconds,
                startEpochMillis = startEpochMillis,
                endEpochMillis = endEpochMillis,
                createdEpochMillis = nowEpochMillis,
                updatedEpochMillis = nowEpochMillis,
            ),
        )
    }

    suspend fun deleteFast(id: Long) {
        dao.deleteById(id)
    }

    suspend fun allSessionsSnapshot(): List<FastSession> = dao.getAllSnapshot().map { it.toDomain() }
    suspend fun allWeightsSnapshot(): List<WeightEntry> = weightDao.getAllSnapshot().map { it.toDomain() }

    suspend fun addWeight(weightKg: Double, recordedEpochMillis: Long = System.currentTimeMillis()) {
        userRequire(weightKg in MIN_WEIGHT_KG..MAX_WEIGHT_KG) { "Enter a realistic weight." }
        val now = System.currentTimeMillis()
        weightDao.insert(
            WeightEntryEntity(
                weightKg = weightKg,
                recordedEpochMillis = recordedEpochMillis,
                createdEpochMillis = now,
            ),
        )
    }

    suspend fun deleteWeight(id: Long) {
        weightDao.deleteById(id)
    }

    suspend fun exportBackupJson(settings: UserSettings): String {
        return backupCodec.encode(settings, allSessionsSnapshot(), allWeightsSnapshot(), System.currentTimeMillis(), moodSnapshot())
    }

    /** Replaces everything with the backup's contents; returns how many unreadable rows were skipped. */
    suspend fun importBackupJson(json: String): Int {
        val backup = backupCodec.decode(json)
        // Import replaces fasts and weigh-ins and leaves mood alone, so readable mood rows can't vouch for the file.
        require(backup.skipped == 0 || backup.sessions.isNotEmpty() || backup.weights.isNotEmpty()) {
            "None of the entries in this backup could be read."
        }
        // Restoring two empty lists would erase this phone's fasts and weigh-ins. A file with only moods has both empty.
        require(
            backup.sessions.isNotEmpty() || backup.weights.isNotEmpty() ||
                (allSessionsSnapshot().isEmpty() && allWeightsSnapshot().isEmpty()),
        ) { "This file has no fasts or weigh-ins to restore." }
        val activeCount = backup.sessions.count { it.endEpochMillis == null }
        require(activeCount <= 1) { "Backup contains more than one active fast." }
        backup.sessions
            .sortedBy { it.startEpochMillis }
            .zipWithNext()
            .forEach { (left, right) ->
                val leftEnd = left.endEpochMillis ?: Long.MAX_VALUE
                require(leftEnd <= right.startEpochMillis) { "Backup contains overlapping fasts." }
            }
        // Both tables change together, or neither does.
        inTransaction {
            dao.replaceAll(
                backup.sessions.map { session ->
                    FastSessionEntity(
                        id = 0,
                        planId = session.planId,
                        planName = session.planName,
                        targetSeconds = session.targetSeconds,
                        startEpochMillis = session.startEpochMillis,
                        endEpochMillis = session.endEpochMillis,
                        createdEpochMillis = session.createdEpochMillis,
                        updatedEpochMillis = session.updatedEpochMillis,
                    )
                },
            )
            weightDao.replaceAll(
                backup.weights.map { entry ->
                    WeightEntryEntity(
                        id = 0,
                        weightKg = entry.weightKg,
                        recordedEpochMillis = entry.recordedEpochMillis,
                        createdEpochMillis = entry.createdEpochMillis,
                    )
                },
            )
        }
        settingsStore.replace(backup.settings)
        return backup.skipped
    }

    /** What [bringBack] would do with [copy], without changing anything. */
    suspend fun previewBringBack(copy: ImportedBackup, nowEpochMillis: Long = System.currentTimeMillis()): BringBackResult =
        merge(allSessionsSnapshot(), allWeightsSnapshot(), settingsStore.settings.first(), copy, nowEpochMillis)

    /**
     * Bring back: merges [copy] in (see [bringBack]); both tables are replaced in one transaction, or neither is.
     * [alsoInTransaction] runs in that same transaction: mood's merge.
     */
    suspend fun bringBack(
        copy: ImportedBackup,
        nowEpochMillis: Long = System.currentTimeMillis(),
        alsoInTransaction: suspend () -> Unit = {},
    ): BringBackResult {
        val settings = settingsStore.settings.first()
        lateinit var result: BringBackResult
        inTransaction {
            result = merge(allSessionsSnapshot(), allWeightsSnapshot(), settings, copy, nowEpochMillis)
            dao.replaceAll(result.sessions.map { it.toEntity() })
            weightDao.replaceAll(result.weights.map { it.toEntity() })
            alsoInTransaction()
        }
        settingsStore.replace(result.settings)
        return result
    }

    /** Wipes fasts and weigh-ins in one transaction, with [alsoInTransaction] (mood's wipe) in it too, then the settings. */
    suspend fun deleteAllLocalData(alsoInTransaction: suspend () -> Unit = {}) {
        inTransaction {
            dao.deleteAll()
            weightDao.deleteAll()
            alsoInTransaction()
        }
        settingsStore.reset()
    }

}
