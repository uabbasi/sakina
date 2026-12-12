package io.abbasi.daybook.mood.backup

import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.MoodDao
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.OTHER_GROUP
import io.abbasi.daybook.mood.importer.inChunks
import io.abbasi.daybook.mood.importer.unusedStarters
import io.abbasi.daybook.mood.importer.untouchedStarters
import io.abbasi.daybook.mood.namedGroup

/** What Bring back leaves in the mood tables, and the counts for its result line. */
data class MoodMerge(
    val lists: MoodLists,
    val prefs: MoodPrefs,
    /** The copy's entries whose uid the phone didn't have. */
    val addedEntries: Int,
    /** Entries on both sides where the copy's was edited later, so it replaced the phone's. */
    val updatedEntries: Int,
    /** The copy's activities whose uid the phone didn't have. */
    val addedActivities: Int,
    /** The groups those added activities are in. */
    val addedActivityGroups: Int = 0,
    /** Unused starter activities, and an empty "Everyday", once the copy brought the owner's own (§4.1). */
    val deletedActivities: Set<String> = emptySet(),
    val deletedGroups: Set<String> = emptySet(),
)

/**
 * Bring back for mood (MOOD_SPEC §4.4), a pure function like the one for fasts.
 * - Every row of both sides, by uid. When both have a uid, the later `updatedEpochMillis` wins; on a tie the phone's
 *   stays. Different uids are always different rows, so several entries a day, or two activities with the same name
 *   (made by hand on two phones), are all kept.
 * - The five default moods are always there, since entries on any phone may use them.
 * - An activity whose group is on neither side moves to "Other", which is made if needed, so it still shows.
 * - Mood settings still at their default on the phone take the copy's value.
 * - When the copy brings activities other than the starter set, the starter activities no entry uses go, and
 *   "Everyday" with them if it's left empty (MOOD_SPEC §4.1): only rows a new install made and nobody changed.
 * Running it again with the same copy changes nothing. An entry deleted on one side comes back if the other has it.
 */
fun bringBackMood(phone: MoodLists, phonePrefs: MoodPrefs, copy: MoodBackup): MoodMerge {
    val theirs = copy.lists
    val moods = union(phone.moods + DEFAULT_MOODS.filter { d -> phone.moods.none { it.uid == d.uid } }, theirs.moods, { it.uid }, { it.updatedEpochMillis })
    val groups = union(phone.groups, theirs.groups, { it.uid }, { it.updatedEpochMillis })
    val activities = union(phone.activities, theirs.activities, { it.uid }, { it.updatedEpochMillis })
    val entries = union(phone.entries, theirs.entries, { it.uid }, { it.updatedEpochMillis })

    val groupUids = groups.mapTo(HashSet()) { it.uid }
    val other = namedGroup(OTHER_GROUP)
    val stray = activities.any { it.groupUid !in groupUids }
    val phoneEntries = phone.entries.associateBy { it.uid }
    val phoneActivities = phone.activities.mapTo(HashSet()) { it.uid }

    val default = MoodPrefs()
    fun <T> pick(field: MoodPrefs.() -> T): T = if (phonePrefs.field() == default.field()) copy.prefs.field() else phonePrefs.field()

    val lists = MoodLists(
        moods = moods,
        groups = if (stray && other.uid !in groupUids) groups + other.copy(order = (groups.maxOfOrNull { it.order } ?: -1) + 1) else groups,
        activities = if (stray) activities.map { if (it.groupUid in groupUids) it else it.copy(groupUid = other.uid) } else activities,
        scales = union(phone.scales, theirs.scales, { it.uid }, { it.updatedEpochMillis }),
        goals = union(phone.goals, theirs.goals, { it.uid }, { it.updatedEpochMillis }),
        entries = entries,
    )
    val ownArrived = theirs.activities.any { it.uid !in untouchedStarters(theirs) }
    val (dropActivities, dropGroups) = if (ownArrived) unusedStarters(lists) else emptySet<String>() to emptySet()

    val added = lists.activities.filter { it.uid !in phoneActivities }
    return MoodMerge(
        lists = lists.copy(
            groups = lists.groups.filter { it.uid !in dropGroups },
            activities = lists.activities.filter { it.uid !in dropActivities },
        ),
        prefs = MoodPrefs(
            enabled = pick { enabled },
            palette = pick { palette },
            showGroups = pick { showGroups },
            activitySort = pick { activitySort },
            daylioExportDate = pick { daylioExportDate },
            daylioImportedAt = pick { daylioImportedAt },
            hiddenGoals = pick { hiddenGoals },
        ),
        addedEntries = entries.count { it.uid !in phoneEntries },
        updatedEntries = entries.count { e -> phoneEntries[e.uid].let { it != null && it != e } },
        addedActivities = added.size,
        addedActivityGroups = added.mapTo(HashSet()) { it.groupUid }.size,
        deletedActivities = dropActivities.filterTo(HashSet()) { it in phoneActivities },
        deletedGroups = dropGroups.filterTo(HashSet()) { g -> phone.groups.any { it.uid == g } },
    )
}

/**
 * Bring back's mood writes, inside the caller's Bring back transaction: [bringBackMood] over the tables as they are,
 * then only the rows that changed. Nothing is deleted but the unused starter set.
 */
suspend fun MoodDao.bringBack(copy: MoodBackup, phonePrefs: MoodPrefs): MoodMerge {
    val phone = lists()
    val merge = bringBackMood(phone, phonePrefs, copy)
    upsertMoods(merge.lists.moods - phone.moods.toSet())
    upsertGroups(merge.lists.groups - phone.groups.toSet())
    upsertActivities(merge.lists.activities - phone.activities.toSet())
    upsertScales(merge.lists.scales - phone.scales.toSet())
    upsertGoals(merge.lists.goals - phone.goals.toSet())
    upsertEntries(merge.lists.entries - phone.entries.toSet())
    merge.deletedActivities.inChunks { deleteActivities(it) }
    merge.deletedGroups.inChunks { deleteGroups(it) }
    return merge
}

/** Both sides by uid, the phone's first: a copy row replaces a phone row only when it was updated later. */
private fun <T> union(phone: List<T>, copy: List<T>, uid: (T) -> String, updated: (T) -> Long): List<T> {
    val byUid = LinkedHashMap<String, T>()
    phone.forEach { byUid[uid(it)] = it }
    copy.forEach { row ->
        val have = byUid[uid(row)]
        if (have == null || updated(row) > updated(have)) byUid[uid(row)] = row
    }
    return byUid.values.toList()
}
