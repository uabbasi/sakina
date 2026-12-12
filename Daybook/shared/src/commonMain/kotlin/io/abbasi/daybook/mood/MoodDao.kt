package io.abbasi.daybook.mood

import androidx.room.Dao
import androidx.room.Query
import androidx.room.Upsert
import kotlinx.coroutines.flow.Flow

/** Every mood table. Its implementation is generated where the @Database is (androidApp until M6). */
@Dao
interface MoodDao {
    @Query("SELECT * FROM moods ORDER BY level DESC, sortOrder, uid")
    fun moods(): Flow<List<Mood>>

    @Query("SELECT * FROM activity_groups ORDER BY sortOrder, uid")
    fun groups(): Flow<List<ActivityGroup>>

    @Query("SELECT * FROM activities ORDER BY sortOrder, uid")
    fun activities(): Flow<List<Activity>>

    @Query("SELECT * FROM scales ORDER BY sortOrder, uid")
    fun scales(): Flow<List<Scale>>

    @Query("SELECT * FROM goals ORDER BY sortOrder, uid")
    fun goals(): Flow<List<Goal>>

    /** Newest first: date, then time, then created time, then uid (§4.1). */
    @Query("SELECT * FROM mood_entries ORDER BY date DESC, minuteOfDay DESC, createdEpochMillis DESC, uid DESC")
    fun entries(): Flow<List<MoodEntry>>

    // Snapshots, for the backup codec and Bring back.
    @Query("SELECT * FROM moods") suspend fun allMoods(): List<Mood>
    @Query("SELECT * FROM activity_groups") suspend fun allGroups(): List<ActivityGroup>
    @Query("SELECT * FROM activities") suspend fun allActivities(): List<Activity>
    @Query("SELECT * FROM scales") suspend fun allScales(): List<Scale>
    @Query("SELECT * FROM goals") suspend fun allGoals(): List<Goal>
    @Query("SELECT * FROM mood_entries") suspend fun allEntries(): List<MoodEntry>

    @Query("SELECT * FROM mood_entries WHERE uid = :uid") suspend fun entry(uid: String): MoodEntry?
    @Query("SELECT COUNT(*) FROM mood_entries WHERE date = :date") suspend fun entryCountOn(date: String): Int
    @Query("SELECT COUNT(*) FROM mood_entries") suspend fun entryCount(): Int

    @Upsert suspend fun upsertMoods(rows: List<Mood>)
    @Upsert suspend fun upsertGroups(rows: List<ActivityGroup>)
    @Upsert suspend fun upsertActivities(rows: List<Activity>)
    @Upsert suspend fun upsertScales(rows: List<Scale>)
    @Upsert suspend fun upsertGoals(rows: List<Goal>)
    @Upsert suspend fun upsertEntries(rows: List<MoodEntry>)

    @Query("DELETE FROM mood_entries WHERE uid = :uid") suspend fun deleteEntry(uid: String)
    @Query("DELETE FROM goals WHERE uid = :uid") suspend fun deleteGoal(uid: String)

    // The Daylio import, and unused starter activities after a Bring back. Callers pass at most 500 uids at a time.
    @Query("DELETE FROM mood_entries WHERE uid IN (:uids)") suspend fun deleteEntries(uids: List<String>)
    @Query("DELETE FROM activities WHERE uid IN (:uids)") suspend fun deleteActivities(uids: List<String>)
    @Query("DELETE FROM activity_groups WHERE uid IN (:uids)") suspend fun deleteGroups(uids: List<String>)

    // Delete local data.
    @Query("DELETE FROM moods") suspend fun deleteAllMoods()
    @Query("DELETE FROM activity_groups") suspend fun deleteAllGroups()
    @Query("DELETE FROM activities") suspend fun deleteAllActivities()
    @Query("DELETE FROM scales") suspend fun deleteAllScales()
    @Query("DELETE FROM goals") suspend fun deleteAllGoals()
    @Query("DELETE FROM mood_entries") suspend fun deleteAllEntries()
}
