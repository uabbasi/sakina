package io.abbasi.daybook.mood

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.datetime.DatePeriod
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.minus

/** Everything the MOOD tab, the sheet, Today's squares and goals line, Log's squares and Settings' goals read. [now] moves on every minute. */
data class MoodState(
    val now: LocalDateTime,
    val prefs: MoodPrefs,
    /** Level 5 first, then each level's own order. */
    val moods: List<Mood>,
    val groups: List<ActivityGroup>,
    val activities: List<Activity>,
    val scales: List<Scale>,
    /** Newest first. */
    val entries: List<MoodEntry>,
    /** False until the tables have been read once: the lists above are empty for now, not for good. */
    val loaded: Boolean = true,
    /** In the owner's order. */
    val goals: List<Goal> = emptyList(),
) {
    val today: LocalDate get() = now.date
    val days: Set<LocalDate> by lazy { entryDays(entries) }
    val moodByUid: Map<String, Mood> by lazy { moods.associateBy { it.uid } }
    /** Each day's mood, the mean level of its entries; color it with [nearestLevel]. */
    val moodByDay: Map<LocalDate, Double> by lazy { dayMoods(entries, moods) }
    val todayEntries: List<MoodEntry> by lazy { entries.filter { it.date == today.toString() } }
    /** Today's "YESTERDAY IS STILL OPEN · ADD IT". */
    val yesterdayIsOpen: Boolean by lazy { yesterdayOpen(days, today) }
    /** Where the MOOD tab's faces save, by the 3:00 AM rule; label them with [facesLabel]. */
    val slot: NewEntrySlot by lazy { newEntrySlot(now, today.minus(DatePeriod(days = 1)) in days) }
    /** Each goal activity's done days. */
    val goalDays: Map<String, Set<LocalDate>> by lazy { goalDays(goals, entries) }
    /** The goals on Today, in order: the line's discs (the due ones) and the sheet's rows (all of them). */
    val todayGoals: List<GoalToday> by lazy { todayGoals(goals, activities, goalDays, prefs.hiddenGoals, today) }
    /** Today's goals line; null when it isn't laid out. */
    val goalLine: GoalLine? by lazy { goalLine(todayGoals) }
    /** Settings → Goals: Active (with "Goals · 4 active") and Ended, each in order. */
    val activeGoals: List<Goal> by lazy { goals.filter { !it.isEnded(today) } }
    val endedGoals: List<Goal> by lazy { goals.filter { it.isEnded(today) } }

    /** A goal's detail sheet. */
    fun goalStats(goal: Goal): GoalStats = goalStats(goal, goalDone(goal, goals, goalDays), today)

    fun levelOf(entry: MoodEntry): Int? = moodByUid[entry.moodUid]?.level

    /** Works out what Today and the MOOD tab read first, so it happens off the main thread. */
    internal fun warm() {
        moodByDay
        todayEntries
        yesterdayIsOpen
        slot
        goalLine
    }

    /** An entry's activities in group order, then activity order (§4.1). */
    fun activitiesOf(entry: MoodEntry): List<Activity> {
        val groupOrder = groups.withIndex().associate { (i, g) -> g.uid to i }
        return activities.filter { it.uid in entry.activityUids }
            .sortedWith(compareBy({ groupOrder[it.groupUid] ?: Int.MAX_VALUE }, { it.order }, { it.uid }))
    }
}

/**
 * Mood's ViewModel, shared by every mood screen. [state] is null until the settings and the goals have been read, which
 * is quick, so the app's first frame can wait for it and neither the MOOD tab nor Today's goals line appears late. The
 * other tables arrive after that ([MoodState.loaded]): with years of entries, reading them all takes long enough that
 * Today mustn't wait for it.
 * Actions report failure through [onFailure] with the line to show (the save sheet shows "Couldn't save. Try again."
 * for anything that isn't a rule's own line).
 */
class MoodViewModel(
    private val repository: MoodRepository,
    private val settings: MoodSettings,
) : ViewModel() {
    private val minutes = flow {
        while (true) {
            val now = repository.now()
            emit(now)
            delay((60 - now.second) * 1000L)
        }
    }

    private val definitions = combine(repository.moods, repository.groups, repository.activities, repository.scales) { m, g, a, s ->
        Definitions(m, g, a, s)
    }.map<Definitions, Definitions?> { it }.onStart { emit(null) }

    private var loadedOnce = false

    private val entries = repository.entries.map<List<MoodEntry>, List<MoodEntry>?> { it }.onStart { emit(null) }

    // The goals come with the settings, not with the other tables: whether Today lays out its goals line (and its two
    // trims) is right on the first frame, and only the discs' fills wait for the entries. It's a small table.
    val state: StateFlow<MoodState?> = combine(definitions, entries, settings.prefs, minutes, repository.goals) { d, entries, prefs, now, goals ->
        MoodState(
            now, prefs, d?.moods.orEmpty(), d?.groups.orEmpty(), d?.activities.orEmpty(), d?.scales.orEmpty(), entries.orEmpty(),
            loaded = d != null && entries != null, goals = goals,
        ).also { it.warm() }
    }.flowOn(Dispatchers.Default)
        // Coming back after the flows stopped (5 s away) starts them again: keep showing what was there meanwhile.
        .filter { it.loaded || !loadedOnce }
        .onEach { if (it.loaded) loadedOnce = true }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    init {
        launch("Couldn't set up mood.", {}) { repository.ensureDefaultMoods() }
    }

    /** Call as the sheet opens: a phone with no activities gets the starter set. */
    fun sheetOpening() = launch("Couldn't load activities.", {}) { repository.ensureStarterActivities() }

    fun save(entry: MoodEntry, onSaved: (MoodEntry) -> Unit = {}, onFailure: (String) -> Unit) =
        launch(SAVE_FAILED, onFailure) { onSaved(repository.saveEntry(entry)) }

    fun delete(uid: String, onFailure: (String) -> Unit = {}) = launch("Could not delete entry.", onFailure) { repository.deleteEntry(uid) }

    fun setFavorite(uid: String, favorite: Boolean) = launch("Could not change the star.", {}) { repository.setFavorite(uid, favorite) }

    fun addActivity(name: String, groupUid: String?, onAdded: (Activity) -> Unit, onFailure: (String) -> Unit) =
        launch("Could not add activity.", onFailure) { onAdded(repository.addActivity(name, groupUid)) }

    fun setGroupExpanded(uid: String, expanded: Boolean) = launch("", {}) { repository.setGroupExpanded(uid, expanded) }

    fun setEnabled(on: Boolean) = launch("", {}) { settings.setEnabled(on) }
    fun setPalette(palette: String) = launch("", {}) { settings.setPalette(palette) }
    fun setShowGroups(on: Boolean) = launch("", {}) { settings.setShowGroups(on) }

    // ---- goals (MoodRepository's goal operations; each sets updatedEpochMillis, so backups and Bring back carry it) ----

    /** + GOAL's ADD GOAL. [showOnToday] off leaves it off Today's line. */
    fun addGoal(
        activityUid: String, repeat: String, weekdays: List<String>, times: Int, showOnToday: Boolean,
        onAdded: (Goal) -> Unit = {}, onFailure: (String) -> Unit,
    ) = launch("Could not add goal.", onFailure) {
        val goal = repository.addGoal(activityUid, repeat, weekdays, times)
        if (!showOnToday) settings.setGoalOnToday(goal.uid, false)
        onAdded(goal)
    }

    fun editGoal(goal: Goal, onSaved: () -> Unit = {}, onFailure: (String) -> Unit) = launch("Could not save goal.", onFailure) {
        repository.editGoal(goal)
        onSaved()
    }
    fun endGoal(uid: String, onFailure: (String) -> Unit = {}) = launch("Could not end goal.", onFailure) { repository.endGoal(uid) }
    fun startGoalAgain(uid: String, onStarted: (Goal) -> Unit = {}, onFailure: (String) -> Unit = {}) =
        launch("Could not start goal.", onFailure) { onStarted(repository.startGoalAgain(uid)) }

    fun deleteGoal(uid: String, onFailure: (String) -> Unit = {}) = launch("Could not delete goal.", onFailure) {
        repository.deleteGoal(uid)
        settings.setGoalOnToday(uid, true)
    }

    /** The ON TODAY switch. */
    fun setGoalOnToday(uid: String, on: Boolean) = launch("", {}) { settings.setGoalOnToday(uid, on) }

    private fun launch(fallback: String, onFailure: (String) -> Unit, block: suspend () -> Unit) {
        viewModelScope.launch {
            try {
                block()
            } catch (e: CancellationException) {
                throw e
            } catch (e: RuleBroken) {
                onFailure(e.message ?: fallback)
            } catch (e: Exception) {
                onFailure(fallback)
            }
        }
    }

    private data class Definitions(val moods: List<Mood>, val groups: List<ActivityGroup>, val activities: List<Activity>, val scales: List<Scale>)

    companion object {
        const val SAVE_FAILED = "Couldn't save. Try again."
    }
}
