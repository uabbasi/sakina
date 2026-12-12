package org.myfastingapp.app.ui

import org.myfastingapp.app.domain.userMessage
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.backup.BackupOffer
import org.myfastingapp.app.backup.BackupState
import org.myfastingapp.app.backup.BringBackResult
import org.myfastingapp.app.backup.CopyPick
import org.myfastingapp.app.backup.HomeBackup
import org.myfastingapp.app.backup.ImportedBackup
import org.myfastingapp.app.backup.UploadResult
import org.myfastingapp.app.backup.bringBackDone
import org.myfastingapp.app.backup.bringBackOverlapNote
import org.myfastingapp.app.backup.bringBackQuestion
import org.myfastingapp.app.backup.copyDate
import org.myfastingapp.app.backup.fromElsewhere
import org.myfastingapp.app.backup.platformLabel
import org.myfastingapp.app.backup.unreachable
import org.myfastingapp.app.data.EndedFast
import org.myfastingapp.app.data.FastRepository
import org.myfastingapp.app.data.SettingsStore
import org.myfastingapp.app.domain.FastPlan
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.FastStats
import org.myfastingapp.app.domain.StatsCalculator
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightUnit
import org.myfastingapp.app.notify.FastNotificationController
import org.myfastingapp.app.notify.FastReminderScheduler
import org.myfastingapp.app.widget.MyFastingAppWidgetProvider

data class MyFastingAppUiState(
    val sessions: List<FastSession> = emptyList(),
    val activeSession: FastSession? = null,
    val weights: List<WeightEntry> = emptyList(),
    val settings: UserSettings = UserSettings(),
    val stats: FastStats = FastStats(),
    /** False until the database and settings have both been read; screens wait for it instead of drawing defaults. */
    val loaded: Boolean = false,
) {
    val selectedPlan: FastPlan = settings.defaultPlan
}

/** A Bring back dry run: the copy, what it would do, and the confirm's words. */
data class BringBackPreview(val copy: ImportedBackup, val result: BringBackResult, val question: String, val note: String?)

class MyFastingAppViewModel(
    private val application: MyFastingAppApplication,
    private val repository: FastRepository,
    private val settingsStore: SettingsStore,
    private val reminderScheduler: FastReminderScheduler,
    private val homeBackup: HomeBackup,
) : ViewModel() {
    private val _messages = MutableSharedFlow<String>()
    val messages: SharedFlow<String> = _messages

    // The fast END FAST last ended, for Undo. A discarded one exists nowhere else, so it dies with the process.
    private var lastEnded: EndedFast? = null

    val uiState: StateFlow<MyFastingAppUiState> = combine(
        repository.sessions,
        repository.weights,
        settingsStore.settings,
    ) { sessions, weights, settings ->
        MyFastingAppUiState(
            sessions = sessions,
            activeSession = sessions.firstOrNull { it.isActive },
            weights = weights,
            settings = settings,
            stats = StatsCalculator.calculate(sessions),
            loaded = true,
        )
    }
        .flowOn(Dispatchers.Default) // stats and trends over years of history stay off the main thread
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), MyFastingAppUiState())

    val homeBackupConfigured get() = homeBackup.configured

    val backupState: StateFlow<BackupState> = homeBackup.state.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), BackupState())
    private val _installId = MutableStateFlow("")
    /** This install's ID, for the status lines; uploads read it from its file themselves. */
    val installId: StateFlow<String> = _installId
    private val _backingUp = MutableStateFlow(false)
    val backingUp: StateFlow<Boolean> = _backingUp
    private val _restore = MutableStateFlow<BackupOffer?>(null)
    /** The Bring back sheet or the Restore screen, while one is open. */
    val restore: StateFlow<BackupOffer?> = _restore
    private val _bringingBack = MutableStateFlow(false)
    val bringingBack: StateFlow<Boolean> = _bringingBack
    private val _bringBackResult = MutableStateFlow<String?>(null)
    /** What the last Bring back did; the sheet shows it in place of its list until it's closed. */
    val bringBackResult: StateFlow<String?> = _bringBackResult
    private var offerCheck: Job? = null

    init {
        refreshExternalSurfaces()
        viewModelScope.launch { _installId.value = homeBackup.installId() }
        checkBackupOffer()
    }

    fun refreshExternalSurfaces() {
        viewModelScope.launch {
            refreshReminderAndWidget()
        }
    }

    fun startFast(plan: FastPlan = uiState.value.selectedPlan) {
        viewModelScope.launch {
            runCatching {
                repository.startFast(plan)
                refreshReminderAndWidget()
            }.onFailure { showMessage(it.userMessage("Could not start fast.")) }
        }
    }

    /** Ends the running fast as of [nowEpochMillis]; one under 10h is discarded. Either way Undo can bring it back. */
    fun endFast(nowEpochMillis: Long = System.currentTimeMillis()) {
        viewModelScope.launch {
            runCatching {
                lastEnded = repository.endActiveFast(nowEpochMillis)
                refreshReminderAndWidget()
            }.onFailure { showMessage(it.userMessage("Could not end fast.")) }
        }
    }

    /** Undo for [endFast]: fast [id] runs again from its original start. */
    fun resumeFast(id: Long) {
        val ended = lastEnded?.running?.takeIf { it.id == id } ?: return
        viewModelScope.launch {
            runCatching {
                repository.resumeFast(ended)
                lastEnded = null
                refreshReminderAndWidget()
            }.onFailure { showMessage(it.userMessage("Could not resume fast.")) }
        }
    }

    fun deleteFast(id: Long) {
        viewModelScope.launch {
            repository.deleteFast(id)
            refreshReminderAndWidget()
        }
    }

    fun editFast(id: Long, startEpochMillis: Long, endEpochMillis: Long) {
        viewModelScope.launch {
            runCatching {
                repository.editFast(id, startEpochMillis, endEpochMillis)
                refreshReminderAndWidget()
            }.onFailure { showMessage(it.userMessage("Could not edit fast.")) }
        }
    }

    fun addCompletedFast(planName: String, targetSeconds: Long, startEpochMillis: Long, endEpochMillis: Long) {
        viewModelScope.launch {
            runCatching {
                repository.addCompletedFast(planName, targetSeconds, startEpochMillis, endEpochMillis)
                refreshReminderAndWidget()
            }.onSuccess {
                showMessage("Fast logged.")
            }.onFailure { showMessage(it.userMessage("Could not log fast.")) }
        }
    }

    fun addWeight(weightKg: Double, recordedEpochMillis: Long = System.currentTimeMillis()) {
        viewModelScope.launch {
            runCatching {
                repository.addWeight(weightKg, recordedEpochMillis)
            }.onFailure { showMessage(it.userMessage("Could not save weight.")) }
        }
    }

    fun deleteWeight(id: Long) {
        viewModelScope.launch {
            repository.deleteWeight(id)
        }
    }

    /** Makes [planId] the default and, if a fast is running, switches it to that plan too. */
    fun selectPlan(planId: String) {
        viewModelScope.launch {
            settingsStore.setDefaultPlan(planId)
            applyPlanToActiveFast()
        }
    }

    fun setCustomPlan(minutes: Int) {
        viewModelScope.launch {
            settingsStore.setCustomFastingMinutes(minutes)
            applyPlanToActiveFast()
        }
    }

    private suspend fun applyPlanToActiveFast() {
        runCatching {
            repository.changeActivePlan(settingsStore.settings.first().defaultPlan)
            refreshReminderAndWidget()
        }.onFailure { showMessage(it.userMessage("Could not change plan.")) }
    }

    fun setSchedule(schedule: FastingSchedule) {
        viewModelScope.launch {
            val before = settingsStore.settings.first().schedule
            settingsStore.setSchedule(schedule)
            // A Last meal soon still showing would give the old start time.
            if (schedule.startMinuteOfDay != before.startMinuteOfDay) {
                FastNotificationController(application).cancel(FastNotificationController.EVENING_NUDGE_ID)
            }
            refreshReminderAndWidget()
        }
    }

    fun setWeightUnit(unit: WeightUnit) {
        viewModelScope.launch {
            settingsStore.setWeightUnit(unit)
        }
    }

    fun setTargetWeightKg(weightKg: Double?) {
        viewModelScope.launch {
            runCatching {
                settingsStore.setTargetWeightKg(weightKg)
            }.onSuccess {
                showMessage("Target weight saved.")
            }.onFailure { showMessage(it.userMessage("Could not save target weight.")) }
        }
    }

    suspend fun exportJson(): String {
        return repository.exportBackupJson(settingsStore.settings.first())
    }

    suspend fun exportCsv(): String {
        return repository.exportSessionsCsv()
    }

    fun importJson(rawJson: String) {
        viewModelScope.launch {
            runCatching {
                val skipped = repository.importBackupJson(rawJson)
                refreshReminderAndWidget()
                showMessage(
                    when (skipped) {
                        0 -> "Restored from the file."
                        1 -> "Restored from the file. Skipped 1 entry that couldn't be read."
                        else -> "Restored from the file. Skipped $skipped entries that couldn't be read."
                    },
                )
            }.onFailure {
                // Decoding and the checks all throw IllegalArgumentException before the first write; their words name
                // internal fields, so they don't show. A failure while writing may have changed something.
                showMessage(
                    if (it is IllegalArgumentException) "Couldn't read that file as a Daybook backup. Nothing was changed."
                    else "Could not restore from the file.",
                )
            }
        }
    }

    /** Backs up first and deletes only after a 200; the phone is then a new install, and the sheet is the undo. */
    fun deleteAllLocalData() {
        viewModelScope.launch {
            _backingUp.value = true
            runCatching {
                homeBackup.deleteLocalData().also { deleted ->
                    if (deleted) refreshReminderAndWidget()
                }
            }.onSuccess { deleted ->
                if (deleted) {
                    _installId.value = homeBackup.installId()
                    showMessage("Local data deleted from this device.")
                    checkBackupOffer()
                } else {
                    showMessage("Can't reach the home server, so nothing was deleted.")
                }
            }.onFailure { showMessage(it.userMessage("Could not delete local data.")) }
            _backingUp.value = false
        }
    }

    fun backUpNow() {
        if (_backingUp.value) return
        viewModelScope.launch {
            _backingUp.value = true
            val result = runCatching { homeBackup.upload(manual = true) }.getOrElse { UploadResult.Refused(0, "") }
            _backingUp.value = false
            val state = backupState.value
            showMessage(
                when (result) {
                    null -> "Nothing to back up yet."
                    is UploadResult.Saved -> "Backed up."
                    UploadResult.Unreachable -> unreachable(state.install == _installId.value && state.okAt != null, state.login)
                    is UploadResult.ServerProblem -> "Home server problem. Your data is safe on this phone."
                    else -> "Daybook couldn't back up. See Settings."
                },
            )
        }
    }

    /** At launch and on each return to the app: shows the Bring back sheet if this install should be asked (rule 3). */
    fun checkBackupOffer() {
        if (offerCheck?.isActive == true || _restore.value != null) return
        offerCheck = viewModelScope.launch {
            val offer = runCatching { homeBackup.offer() }.getOrNull() ?: return@launch
            if (_restore.value == null) {
                _bringBackResult.value = null
                _restore.value = offer
            }
        }
    }

    /** Settings → Restore: every copy on the home server. */
    fun openRestore() {
        viewModelScope.launch {
            runCatching { homeBackup.restoreList() }
                .onSuccess { list ->
                    if (list.rows.isEmpty()) {
                        showMessage("No backups on the home server yet.")
                    } else {
                        _bringBackResult.value = null
                        _restore.value = list
                    }
                }
                .onFailure { showMessage(it.userMessage("Can't reach the home server.")) }
        }
    }

    /**
     * Closes the sheet or the Restore screen. From the sheet before a Bring back, that's Not now: quiet for this install
     * from here on. After one, it only dismisses the result.
     */
    fun closeRestore() {
        val open = _restore.value ?: return
        // A Bring back under way is an answer too; its result shows as a message if the sheet is gone by then.
        val broughtBack = _bringBackResult.value != null || _bringingBack.value
        _restore.value = null
        _bringBackResult.value = null
        if (!open.fullList && !broughtBack) viewModelScope.launch { homeBackup.answer(notNow = true) }
    }

    /** The dry run behind Bring back's confirm. */
    suspend fun previewBringBack(pick: CopyPick): Result<BringBackPreview> = runCatching {
        val row = _restore.value?.rows?.firstOrNull { it.id == pick.install }
        val copyInfo = row?.backups?.firstOrNull { it.name == pick.name }
        val copy = homeBackup.download(pick)
        val result = withContext(Dispatchers.Default) { repository.previewBringBack(copy) }
        val date = copyInfo?.let { copyDate(it, System.currentTimeMillis()) } ?: pick.name
        BringBackPreview(copy, result, bringBackQuestion(result, platformLabel(copyInfo), date, fromElsewhere(copyInfo)), bringBackOverlapNote(result))
    }

    fun bringBack(preview: BringBackPreview) {
        if (_bringingBack.value) return
        viewModelScope.launch {
            _bringingBack.value = true
            runCatching { homeBackup.bringBack(preview.copy) }
                .onSuccess { result ->
                    if (result == null) {
                        showMessage("Can't reach the home server, so nothing was changed.")
                    } else {
                        refreshReminderAndWidget()
                        // Shown in the sheet until closed; if the sheet was closed meanwhile, as a message.
                        if (_restore.value != null) _bringBackResult.value = bringBackDone(result) else showMessage(bringBackDone(result))
                    }
                }
                .onFailure { showMessage(it.userMessage("Could not restore that copy.")) }
            _bringingBack.value = false
        }
    }

    private fun showMessage(message: String) {
        viewModelScope.launch { _messages.emit(message) }
    }

    // Off the main thread (the receivers run it on IO too): its alarm, notification and widget calls would
    // otherwise stall the frames of the start moment and the end summary.
    private suspend fun refreshReminderAndWidget() = withContext(Dispatchers.IO) {
        repository.repairActivePlanTarget()
        val active = repository.activeSession.first()
        val settings = settingsStore.settings.first()
        // Everything here comes from the app on screen, so a card swiped away comes back.
        reminderScheduler.schedule(active, settings, appOpen = true)
        MyFastingAppWidgetProvider.updateWidgets(application)
    }

    companion object {
        fun factory(
            application: MyFastingAppApplication,
            repository: FastRepository,
            settingsStore: SettingsStore,
            reminderScheduler: FastReminderScheduler,
            homeBackup: HomeBackup,
        ): ViewModelProvider.Factory = object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T {
                return MyFastingAppViewModel(application, repository, settingsStore, reminderScheduler, homeBackup) as T
            }
        }
    }
}
