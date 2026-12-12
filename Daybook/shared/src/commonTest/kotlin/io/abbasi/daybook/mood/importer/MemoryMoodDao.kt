package io.abbasi.daybook.mood.importer

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.emptyPreferences
import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodDao
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.backup.MoodLists
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.flowOf

/**
 * The mood tables in memory, for JVM tests of code that writes through [MoodDao]. [transaction] rolls every table back
 * when its block throws, as Room's does; [failAt] makes the named write throw, to stand in for a crash halfway.
 */
class MemoryMoodDao(start: MoodLists = MoodLists()) : MoodDao {
    private val moods = LinkedHashMap<String, Mood>()
    private val groups = LinkedHashMap<String, ActivityGroup>()
    private val activities = LinkedHashMap<String, Activity>()
    private val scales = LinkedHashMap<String, Scale>()
    private val goals = LinkedHashMap<String, Goal>()
    private val entries = LinkedHashMap<String, MoodEntry>()
    var failAt: String? = null
    var writes = 0
        private set

    init {
        restore(start)
    }

    fun snapshot() = MoodLists(moods.values.toList(), groups.values.toList(), activities.values.toList(), scales.values.toList(), goals.values.toList(), entries.values.toList())

    private fun restore(lists: MoodLists) {
        moods.clear(); groups.clear(); activities.clear(); scales.clear(); goals.clear(); entries.clear()
        lists.moods.forEach { moods[it.uid] = it }
        lists.groups.forEach { groups[it.uid] = it }
        lists.activities.forEach { activities[it.uid] = it }
        lists.scales.forEach { scales[it.uid] = it }
        lists.goals.forEach { goals[it.uid] = it }
        lists.entries.forEach { entries[it.uid] = it }
    }

    suspend fun transaction(block: suspend () -> Unit) {
        val before = snapshot()
        try {
            block()
        } catch (e: Throwable) {
            restore(before)
            throw e
        }
    }

    private fun write(name: String) {
        writes++
        if (failAt == name) throw IllegalStateException("killed at $name")
    }

    override fun moods(): Flow<List<Mood>> = flowOf(moods.values.toList())
    override fun groups(): Flow<List<ActivityGroup>> = flowOf(groups.values.toList())
    override fun activities(): Flow<List<Activity>> = flowOf(activities.values.toList())
    override fun scales(): Flow<List<Scale>> = flowOf(scales.values.toList())
    override fun goals(): Flow<List<Goal>> = flowOf(goals.values.toList())
    override fun entries(): Flow<List<MoodEntry>> = flowOf(entries.values.toList())
    override suspend fun allMoods() = moods.values.toList()
    override suspend fun allGroups() = groups.values.toList()
    override suspend fun allActivities() = activities.values.toList()
    override suspend fun allScales() = scales.values.toList()
    override suspend fun allGoals() = goals.values.toList()
    override suspend fun allEntries() = entries.values.toList()
    override suspend fun entry(uid: String) = entries[uid]
    override suspend fun entryCountOn(date: String) = entries.values.count { it.date == date }
    override suspend fun entryCount() = entries.size
    override suspend fun upsertMoods(rows: List<Mood>) { write("moods"); rows.forEach { moods[it.uid] = it } }
    override suspend fun upsertGroups(rows: List<ActivityGroup>) { write("groups"); rows.forEach { groups[it.uid] = it } }
    override suspend fun upsertActivities(rows: List<Activity>) { write("activities"); rows.forEach { activities[it.uid] = it } }
    override suspend fun upsertScales(rows: List<Scale>) { write("scales"); rows.forEach { scales[it.uid] = it } }
    override suspend fun upsertGoals(rows: List<Goal>) { write("goals"); rows.forEach { goals[it.uid] = it } }
    override suspend fun upsertEntries(rows: List<MoodEntry>) { write("entries"); rows.forEach { entries[it.uid] = it } }
    override suspend fun deleteEntry(uid: String) { write("deleteEntry"); entries.remove(uid) }
    override suspend fun deleteGoal(uid: String) { write("deleteGoal"); goals.remove(uid) }
    override suspend fun deleteEntries(uids: List<String>) { write("deleteEntries"); uids.forEach { entries.remove(it) } }
    override suspend fun deleteActivities(uids: List<String>) { write("deleteActivities"); uids.forEach { activities.remove(it) } }
    override suspend fun deleteGroups(uids: List<String>) { write("deleteGroups"); uids.forEach { groups.remove(it) } }
    override suspend fun deleteAllMoods() = moods.clear()
    override suspend fun deleteAllGroups() = groups.clear()
    override suspend fun deleteAllActivities() = activities.clear()
    override suspend fun deleteAllScales() = scales.clear()
    override suspend fun deleteAllGoals() = goals.clear()
    override suspend fun deleteAllEntries() = entries.clear()
}

/** A settings DataStore in memory. */
class MemoryPreferences : DataStore<Preferences> {
    private val state = MutableStateFlow(emptyPreferences())
    override val data: Flow<Preferences> = state
    override suspend fun updateData(transform: suspend (t: Preferences) -> Preferences): Preferences = transform(state.value).also { state.value = it }
}
