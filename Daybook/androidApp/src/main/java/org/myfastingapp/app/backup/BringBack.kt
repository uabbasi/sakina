package org.myfastingapp.app.backup

import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry
import java.util.Locale

/** What Bring back leaves on the phone, and the counts its confirm and result messages use. */
data class BringBackResult(
    /** Every fast afterwards, oldest first. The phone's keep their ids; brought-back ones have id 0. */
    val sessions: List<FastSession>,
    val weights: List<WeightEntry>,
    val settings: UserSettings,
    /** Readable fasts and weigh-ins in the copy. */
    val copyFasts: Int,
    val copyWeights: Int,
    val addedFasts: Int,
    val addedWeights: Int,
    /** The phone's fasts left out because a shorter fast from the copy overlaps them. */
    val replacedFasts: Int,
    /** Fasts in the copy that overlap a fast on the phone (exact duplicates don't count). */
    val overlaps: Int,
    /** Unreadable rows in the copy, skipped, mood's included. */
    val skipped: Int,
    /** Readable mood entries, activities and groups in the copy (schema 4). */
    val copyMoodEntries: Int = 0,
    val copyActivities: Int = 0,
    val copyGroups: Int = 0,
    /** Filled in by the mood merge (MoodBringBack.kt), which runs in the same transaction. */
    val addedMoodEntries: Int = 0,
    val updatedMoodEntries: Int = 0,
    val addedActivities: Int = 0,
    /** The groups the added activities are in, and the unused starter activities the merge removed. */
    val addedActivityGroups: Int = 0,
    val removedStarters: Int = 0,
) {
    /** A file from elsewhere with only mood definitions: the owner's activities before his entries arrive. */
    val definitionsOnly: Boolean get() = copyFasts == 0 && copyWeights == 0 && copyMoodEntries == 0 && copyActivities > 0
}

/**
 * Bring back: merges [copy] into the phone's rows, which never lose anything the copy doesn't replace.
 * - An exact duplicate (same start and end, or both running with the same start) counts once, as the phone's row.
 * - Otherwise fasts are taken shortest first (a running one counts as ending [now]; on a tie the phone's goes first)
 *   and each is kept unless it overlaps one already kept. A forgotten END FAST or a stale running fast is almost
 *   always the longer copy, so that's the one left out. The result has no overlaps and at most one running fast.
 * - Weigh-ins: both sides, less the copy's exact duplicates (same time and weight).
 * - Settings still at their default on the phone take the copy's value.
 * Running it again with the same copy changes nothing.
 */
fun bringBack(
    phoneSessions: List<FastSession>,
    phoneWeights: List<WeightEntry>,
    phoneSettings: UserSettings,
    copy: ImportedBackup,
    now: Long,
): BringBackResult {
    val phoneFastKeys = phoneSessions.mapTo(HashSet()) { it.startEpochMillis to it.endEpochMillis }
    val incoming = copy.sessions
        .map { FastSession(0, it.planId, it.planName, it.targetSeconds, it.startEpochMillis, it.endEpochMillis, it.createdEpochMillis, it.updatedEpochMillis) }
        .filter { (it.startEpochMillis to it.endEpochMillis) !in phoneFastKeys }
        .distinctBy { it.startEpochMillis to it.endEpochMillis }

    // sortedBy is stable and the phone's rows come first, so they win ties.
    val kept = ArrayList<FastSession>()
    (phoneSessions + incoming).sortedBy { it.durationMillis(now) }.forEach { fast ->
        val at = insertionPoint(kept, fast)
        if (at >= 0) kept.add(at, fast)
    }
    val keptSet = kept.toHashSet()
    val phoneByStart = phoneSessions.sortedBy { it.startEpochMillis }

    val phoneWeightKeys = phoneWeights.mapTo(HashSet()) { it.recordedEpochMillis to it.weightKg }
    val newWeights = copy.weights
        .filter { (it.recordedEpochMillis to it.weightKg) !in phoneWeightKeys }
        .distinctBy { it.recordedEpochMillis to it.weightKg }
        .map { WeightEntry(0, it.weightKg, it.recordedEpochMillis, it.createdEpochMillis) }

    val default = UserSettings()
    fun <T> pick(field: UserSettings.() -> T): T =
        if (phoneSettings.field() == default.field()) copy.settings.field() else phoneSettings.field()

    return BringBackResult(
        sessions = kept,
        weights = phoneWeights + newWeights,
        settings = phoneSettings.copy(
            defaultPlanId = pick { defaultPlanId },
            customFastingMinutes = pick { customFastingMinutes },
            weightUnit = pick { weightUnit },
            targetWeightKg = pick { targetWeightKg },
            schedule = pick { schedule },
        ),
        copyFasts = copy.sessions.size,
        copyWeights = copy.weights.size,
        addedFasts = incoming.count { it in keptSet },
        addedWeights = newWeights.size,
        replacedFasts = phoneSessions.count { it !in keptSet },
        overlaps = incoming.count { insertionPoint(phoneByStart, it) < 0 },
        skipped = copy.skipped + copy.mood.skipped,
        copyMoodEntries = copy.mood.lists.entries.size,
        copyActivities = copy.mood.lists.activities.size,
        copyGroups = copy.mood.lists.groups.size,
    )
}

/**
 * Where [fast] goes in [sorted] (non-overlapping fasts by start), or -1 if it overlaps one of them. Neighbors are
 * enough: fasts that don't overlap, sorted by start, are sorted by end too. Running fasts never end.
 */
private fun insertionPoint(sorted: List<FastSession>, fast: FastSession): Int {
    val start = fast.startEpochMillis
    val end = fast.endEpochMillis ?: Long.MAX_VALUE
    val found = sorted.binarySearchBy(start) { it.startEpochMillis }
    if (found >= 0) return -1
    val at = -found - 1
    val before = sorted.getOrNull(at - 1)
    val after = sorted.getOrNull(at)
    if (before != null && (before.endEpochMillis ?: Long.MAX_VALUE) > start) return -1
    if (after != null && after.startEpochMillis < end) return -1
    return at
}

/**
 * "Restore 342 fasts and 118 weigh-ins from the Android backup of Oct 12?", or from the file “From file” of Mar 14.
 * With mood: "… 342 fasts, 118 weigh-ins and 2,888 mood entries …"; a file of definitions only: "… 240 activities in
 * 12 groups …". The date never breaks across lines.
 */
fun bringBackQuestion(result: BringBackResult, label: String, date: String, fromElsewhere: Boolean = false): String {
    val day = date.replace(' ', '\u00A0')
    val from = if (fromElsewhere) "the file “$label” of $day" else "the $label backup of $day"
    val what = when {
        result.definitionsOnly -> "${activities(result.copyActivities)} in ${count(result.copyGroups, "group")}"
        else -> counts(result.copyFasts, result.copyWeights, result.copyMoodEntries.takeIf { it > 0 })
    }
    return "Restore $what from $from?"
}

/** The confirm's second line, when the copy overlaps fasts on this phone. */
fun bringBackOverlapNote(result: BringBackResult): String? = when (result.overlaps) {
    0 -> null
    1 -> "1 fast overlaps with a fast on this phone. Daybook keeps the shorter one."
    else -> "${result.overlaps} fasts overlap with fasts on this phone. Daybook keeps the shorter of each pair."
}

/**
 * "Added 333 fasts and 118 weigh-ins. Replaced 1 fast with a shorter copy. Skipped 2 unreadable entries." With mood:
 * "Added … and 2,888 mood entries. Updated 3 mood entries with newer edits."
 */
fun bringBackDone(result: BringBackResult): String = buildList {
    // A file of activities only says so, and where the Daylio history comes from: without that, "Added 0 activities."
    // reads as if nothing came in (owner feedback on MOOD2).
    when {
        !result.definitionsOnly -> add("Added ${counts(result.addedFasts, result.addedWeights, result.addedMoodEntries.takeIf { result.copyMoodEntries > 0 })}.")
        result.addedActivities > 0 -> add("Added ${activities(result.addedActivities)} in ${count(result.addedActivityGroups, "group")}.")
        result.copyActivities == 1 -> add("You already have this activity.")
        else -> add("You already have these ${activities(result.copyActivities)}.")
    }
    if (result.removedStarters > 0) add("Removed ${count(result.removedStarters, "starter activity", "starter activities")} you hadn't used.")
    if (result.definitionsOnly) add("This file has no entries. Your Daylio history comes in from Settings → Mood → Bring in Daylio history.")
    if (result.updatedMoodEntries > 0) add("Updated ${moodEntries(result.updatedMoodEntries)} with newer edits.")
    when (result.replacedFasts) {
        0 -> Unit
        1 -> add("Replaced 1 fast with a shorter copy.")
        else -> add("Replaced ${result.replacedFasts} fasts with shorter copies.")
    }
    when (result.skipped) {
        0 -> Unit
        1 -> add("Skipped 1 unreadable entry.")
        else -> add("Skipped ${result.skipped} unreadable entries.")
    }
}.joinToString(" ")

internal fun count(n: Int, noun: String, plural: String = "${noun}s") = if (n == 1) "1 $noun" else "${"%,d".format(Locale.US, n)} $plural"

private fun moodEntries(n: Int) = count(n, "mood entry", "mood entries")

private fun activities(n: Int) = count(n, "activity", "activities")

/** "342 fasts and 118 weigh-ins", or with mood entries "342 fasts, 118 weigh-ins and 2,888 mood entries". */
private fun counts(fasts: Int, weights: Int, moodEntries: Int?) =
    if (moodEntries == null) "${count(fasts, "fast")} and ${count(weights, "weigh-in")}"
    else "${count(fasts, "fast")}, ${count(weights, "weigh-in")} and ${moodEntries(moodEntries)}"
