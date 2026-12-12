package io.abbasi.daybook.mood

import kotlin.time.Clock
import kotlinx.coroutines.flow.Flow
import kotlinx.datetime.DatePeriod
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.minus
import kotlinx.datetime.toLocalDateTime

/**
 * Mood's data: the six tables as flows, and every change the MOOD1 screens make. Changes that break a rule throw
 * [RuleBroken] with the line to show. HomeBackup watches these flows, as it watches fasts, to back up
 * after each change.
 */
class MoodRepository(
    private val dao: MoodDao,
    /** Runs the block in one Room transaction (androidApp passes database.withTransaction). */
    private val inTransaction: suspend (suspend () -> Unit) -> Unit,
    private val clock: Clock = Clock.System,
    private val zone: () -> TimeZone = { TimeZone.currentSystemDefault() },
    private val newUid: () -> String = { randomUid() },
) {
    val moods: Flow<List<Mood>> = dao.moods()
    val groups: Flow<List<ActivityGroup>> = dao.groups()
    val activities: Flow<List<Activity>> = dao.activities()
    val scales: Flow<List<Scale>> = dao.scales()
    val goals: Flow<List<Goal>> = dao.goals()

    /** Newest first. */
    val entries: Flow<List<MoodEntry>> = dao.entries()

    fun now(): LocalDateTime = clock.now().toLocalDateTime(zone())

    /** The five default moods exist from the first launch. A renamed default is left as it is. */
    suspend fun ensureDefaultMoods() {
        val have = dao.allMoods().mapTo(HashSet()) { it.uid }
        val missing = DEFAULT_MOODS.filter { it.uid !in have }
        if (missing.isNotEmpty()) dao.upsertMoods(missing)
    }

    /** The starter activities, made the first time the sheet opens with no activities at all (§4.1). */
    suspend fun ensureStarterActivities() = inTransaction {
        if (dao.allActivities().isEmpty()) {
            val (group, activities) = starterSet()
            if (dao.allGroups().none { it.uid == group.uid }) dao.upsertGroups(listOf(group))
            dao.upsertActivities(activities)
        }
    }

    /** Where a new entry started now lands, by the 3:00 AM rule. */
    suspend fun newEntrySlot(): NewEntrySlot {
        val now = now()
        val yesterday = now.date.minus(DatePeriod(days = 1))
        return newEntrySlot(now, yesterdayHasEntry = dao.entryCountOn(yesterday.toString()) > 0)
    }

    /**
     * Saves a new entry (blank [MoodEntry.uid]) or an edit, and returns the row as stored. Created, updated, source and
     * imported times are set here. Moving an imported entry to another date gives it a new uid and makes it a
     * Daybook entry (§5.7), so a later update from Daylio can't clash with it.
     */
    suspend fun saveEntry(entry: MoodEntry): MoodEntry {
        val nowMillis = clock.now().toEpochMilliseconds()
        var saved: MoodEntry? = null
        inTransaction {
            val old = if (entry.uid.isBlank()) null else dao.entry(entry.uid)
            val row = when {
                old == null -> entry.copy(
                    uid = entry.uid.ifBlank { newUid() }, source = MoodEntry.DAYBOOK, importedEpochMillis = null,
                    createdEpochMillis = nowMillis, updatedEpochMillis = nowMillis,
                )
                old.source == MoodEntry.DAYLIO && old.date != entry.date -> entry.copy(
                    uid = newUid(), source = MoodEntry.DAYBOOK, importedEpochMillis = null,
                    createdEpochMillis = old.createdEpochMillis, updatedEpochMillis = nowMillis,
                )
                else -> entry.copy(
                    source = old.source, importedEpochMillis = old.importedEpochMillis,
                    createdEpochMillis = old.createdEpochMillis, updatedEpochMillis = nowMillis,
                )
            }
            entryProblem(row, now(), dao.allMoods(), dao.allActivities(), dao.allScales())
                ?.let { throw RuleBroken(it) }
            if (old != null && old.uid != row.uid) dao.deleteEntry(old.uid)
            dao.upsertEntries(listOf(row))
            saved = row
        }
        return checkNotNull(saved)
    }

    suspend fun deleteEntry(uid: String) = dao.deleteEntry(uid)

    /** The star. It counts as an edit, so it travels through Bring back (later update wins). */
    suspend fun setFavorite(uid: String, favorite: Boolean) = inTransaction {
        val old = dao.entry(uid)
        if (old != null && old.favorite != favorite) {
            dao.upsertEntries(listOf(old.copy(favorite = favorite, updatedEpochMillis = clock.now().toEpochMilliseconds())))
        }
    }

    /**
     * The form's inline Add: a new activity at the end of [groupUid], or of the "Other" group (made if needed) when
     * that's null. Its icon is empty, so it shows as a monogram until one is picked.
     */
    suspend fun addActivity(name: String, groupUid: String?): Activity {
        val nowMillis = clock.now().toEpochMilliseconds()
        var added: Activity? = null
        inTransaction {
            val activities = dao.allActivities()
            activityNameProblem(name, activities)?.let { throw RuleBroken(it) }
            val groups = dao.allGroups()
            val group = groups.firstOrNull { it.uid == groupUid } ?: groups.firstOrNull { it.uid == namedGroup(OTHER_GROUP).uid }
                ?: namedGroup(OTHER_GROUP, order = (groups.maxOfOrNull { it.order } ?: -1) + 1)
                    .copy(createdEpochMillis = nowMillis, updatedEpochMillis = nowMillis)
                    .also { dao.upsertGroups(listOf(it)) }
            val order = (activities.filter { it.groupUid == group.uid }.maxOfOrNull { it.order } ?: -1) + 1
            val activity = Activity(
                uid = newUid(), name = name.trim(), groupUid = group.uid, order = order,
                createdEpochMillis = nowMillis, updatedEpochMillis = nowMillis,
            )
            dao.upsertActivities(listOf(activity))
            added = activity
        }
        return checkNotNull(added)
    }

    /** A group header's collapse or expand, remembered and backed up. */
    suspend fun setGroupExpanded(uid: String, expanded: Boolean) = inTransaction {
        val group = dao.allGroups().firstOrNull { it.uid == uid }
        if (group != null && group.expanded != expanded) {
            dao.upsertGroups(listOf(group.copy(expanded = expanded, updatedEpochMillis = clock.now().toEpochMilliseconds())))
        }
    }

    /**
     * + GOAL: a goal on [activityUid] from today, last in the list. [repeat] is a [Goal] constant; [weekdays] ("MONDAY" …)
     * are for daily goals, none meaning every day; [times] for weekly (1–6) and monthly (1–31) ones.
     */
    suspend fun addGoal(activityUid: String, repeat: String, weekdays: List<String> = emptyList(), times: Int = 1): Goal {
        val nowMillis = clock.now().toEpochMilliseconds()
        var added: Goal? = null
        inTransaction {
            val goal = checkedGoal(
                Goal(
                    uid = newUid(), activityUid = activityUid, repeat = repeat, weekdays = weekdays, times = times,
                    startDate = now().date.toString(), order = (dao.allGoals().maxOfOrNull { it.order } ?: -1) + 1,
                    createdEpochMillis = nowMillis, updatedEpochMillis = nowMillis,
                ),
            )
            dao.upsertGoals(listOf(goal))
            added = goal
        }
        return checkNotNull(added)
    }

    /** EDIT: [goal] as changed (activity, name, how often, note, dates). Its created time stays as stored. */
    suspend fun editGoal(goal: Goal) = inTransaction {
        val old = dao.allGoals().firstOrNull { it.uid == goal.uid } ?: throw RuleBroken("That goal is gone.")
        val row = checkedGoal(goal.copy(createdEpochMillis = old.createdEpochMillis, updatedEpochMillis = clock.now().toEpochMilliseconds()))
        if (row != old) dao.upsertGoals(listOf(row))
    }

    /**
     * END GOAL: it ran until yesterday (today, for one that started today) and is archived, so it leaves Today now. Its
     * history stays. An ended goal is left as it is.
     */
    suspend fun endGoal(uid: String) = inTransaction {
        val today = now().date
        val old = dao.allGoals().firstOrNull { it.uid == uid }
        if (old != null && !old.isEnded(today)) {
            val end = maxOf(today.minus(DatePeriod(days = 1)), LocalDate.parse(old.startDate))
            dao.upsertGoals(listOf(old.copy(endDate = end.toString(), archived = true, updatedEpochMillis = clock.now().toEpochMilliseconds())))
        }
    }

    /** START AGAIN: a new goal like [uid] from today, in its place in the list. The old one keeps its history. */
    suspend fun startGoalAgain(uid: String): Goal {
        val nowMillis = clock.now().toEpochMilliseconds()
        var added: Goal? = null
        inTransaction {
            val old = dao.allGoals().firstOrNull { it.uid == uid } ?: throw RuleBroken("That goal is gone.")
            val goal = checkedGoal(
                old.copy(
                    uid = newUid(), startDate = now().date.toString(), endDate = null, archived = false,
                    createdEpochMillis = nowMillis, updatedEpochMillis = nowMillis,
                ),
            )
            dao.upsertGoals(listOf(goal))
            added = goal
        }
        return checkNotNull(added)
    }

    /** DELETE GOAL: the goal goes; its days stay in the entries. */
    suspend fun deleteGoal(uid: String) = dao.deleteGoal(uid)

    /** A goal as stored: daily weekdays in week order (none = all seven), and only the fields its repeat uses. */
    private suspend fun checkedGoal(goal: Goal): Goal {
        val row = if (goal.repeat == Goal.DAILY) goal.copy(weekdays = GOAL_WEEK.filter { it in goal.weekdays }.ifEmpty { GOAL_WEEK }, times = 1)
        else goal.copy(weekdays = emptyList())
        if (dao.allActivities().none { it.uid == row.activityUid }) throw RuleBroken("Pick an activity.")
        goalProblem(row)?.let { throw RuleBroken(it) }
        return row
    }

    /**
     * Delete local data: every mood row, then the five default moods again, as on a new install, so the next entry
     * saves without a relaunch.
     */
    suspend fun deleteAll() = inTransaction {
        dao.deleteAllEntries()
        dao.deleteAllGoals()
        dao.deleteAllScales()
        dao.deleteAllActivities()
        dao.deleteAllGroups()
        dao.deleteAllMoods()
        dao.upsertMoods(DEFAULT_MOODS)
    }
}
