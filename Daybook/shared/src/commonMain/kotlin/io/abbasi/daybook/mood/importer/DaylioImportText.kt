package io.abbasi.daybook.mood.importer

import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

// The import's words (MOOD_SPEC §5.4, §5.6, §5.7), from a plan's counts. Counts carry thousands separators everywhere.

/** "Bring in 2,888 Daylio entries from the export of Sep 26?", or for an update "Update from the Daylio export of Oct 10?" */
fun importQuestion(plan: ImportPlan, today: LocalDate): String {
    val of = exportDay(plan, today)
    return when {
        plan.first -> "Bring in ${countOf(plan.entries, "Daylio entry", "Daylio entries")} from the export of $of?"
        plan.nothingNew -> "Nothing new"
        else -> "Update from the Daylio export of $of?"
    }
}

/** The result's title: "Daylio history is in", or after an update "Updated from the export of Sep 28". */
fun importDoneTitle(plan: ImportPlan, today: LocalDate): String =
    if (plan.first) "Daylio history is in" else "Updated from the export of ${exportDay(plan, today)}"

/** The day the export is named for: the one in the CSV's name, else its newest entry's. */
private fun exportDay(plan: ImportPlan, today: LocalDate) = shortDate(plan.export.nameDate ?: plan.streakTo ?: plan.lastDay ?: today, today)

/** "2,049 days in a row to Sep 25", or null for a run under 2 days. */
private fun streakWords(plan: ImportPlan, today: LocalDate): String? =
    if (plan.streak < 2) null else "${grouped(plan.streak)} days in a row" + plan.streakTo?.let { " to ${shortDate(it, today)}" }.orEmpty()

/** The dry run's lines under the question, in order; the "Remove them" box is [removeLine], quieter lines [importNotes]. */
fun importDetails(plan: ImportPlan, today: LocalDate): List<String> = buildList {
    if (plan.first) {
        val range = if (plan.firstDay == null || plan.lastDay == null) "" else ", ${longDate(plan.firstDay)} to ${longDate(plan.lastDay)}"
        add(
            listOfNotNull(
                countOf(plan.days, "day") + range,
                "${countOf(plan.activities, "activity", "activities")} in ${countOf(plan.groups, "group")}" + if (plan.archived > 0) ", ${grouped(plan.archived)} archived" else "",
                countOf(plan.scales, "scale").takeIf { plan.scales > 0 },
                countOf(plan.goals, "goal").takeIf { plan.goals > 0 },
                "icons for ${countOf(plan.icons, "activity", "activities")}, letters for ${grouped(plan.activities - plan.icons)}".takeIf { plan.activities > 0 },
                streakWords(plan, today),
            ).joinToString(" · ") + ".",
        )
        if (plan.daybookAfter > 0) {
            val last = plan.streakTo?.let { shortDate(it, today) }
            add(
                if (plan.daybookAfter == 1) "1 entry you made in Daybook is dated after $last, this export's last day. Updates won't bring in Daylio's entry for that day while it's there."
                else "${grouped(plan.daybookAfter)} entries you made in Daybook are dated after $last, this export's last day. Updates won't bring in Daylio's entries for those days while they're there.",
            )
        }
    } else if (plan.nothingNew) {
        // Days the export has but Daybook keeps as they are: say so, or "nothing new" reads as if Daylio's were in.
        val kept = listOfNotNull(
            (countOf(plan.keptEdited, "day") + " kept as you edited it in Daybook").takeIf { plan.keptEdited > 0 },
            (countOf(plan.keptDaybook, "day") + " kept, made in Daybook").takeIf { plan.keptDaybook > 0 },
        )
        add(
            if (kept.isEmpty()) "The export of ${exportDay(plan, today)} has nothing Daybook doesn't already have."
            else "Nothing from the export of ${exportDay(plan, today)} comes in: ${kept.joinToString(" · ")}.",
        )
    } else {
        add(
            listOfNotNull(
                countOf(plan.newDays, "new day").takeIf { plan.newDays > 0 },
                countOf(plan.changedDays, "changed day").takeIf { plan.changedDays > 0 },
                (countOf(plan.keptEdited, "day") + " kept as you edited it in Daybook").takeIf { plan.keptEdited > 0 },
                (countOf(plan.keptDaybook, "day") + " kept, made in Daybook").takeIf { plan.keptDaybook > 0 },
                (countOf(plan.removedDays, "day") + " removed in Daylio").takeIf { plan.removedDays > 0 },
            ).ifEmpty { listOf("Only activities and scales change") }.joinToString(" · ") + ".",
        )
        if (plan.noLongerUsed.isNotEmpty()) {
            add("${countOf(plan.noLongerUsed.size, "activity", "activities")} no longer used: ${plan.noLongerUsed.joinToString(", ")} (archived).")
        }
    }
}

/** The dry run's quieter lines, after the counts: what stays in Daylio, what was skipped, what the .daylio changed. */
fun importNotes(plan: ImportPlan): List<String> = buildList {
    if (plan.export.stays.isNotEmpty()) add("Stays in Daylio: ${plan.export.stays.joinToString(" · ")}.")
    val report = plan.export.report
    if (report.unreadable > 0) add("Skipped ${countOf(report.unreadable, "row")} that couldn't be read.")
    if (plan.futureRows > 0) add("Skipped ${countOf(plan.futureRows, "row")} dated after today.")
    if (report.scalePartsSkipped > 0) add("Skipped ${countOf(report.scalePartsSkipped, "scale value")} that couldn't be read.")
    if (report.weekdayMismatch > 0) add("${countOf(report.weekdayMismatch, "row")} had a weekday that didn't match the date; the date was used.")
    if (report.caseMerged > 0) {
        add("${countOf(report.caseMerged, "activity name")} differed from another only in capitals and became one, as spelled most recently.")
    }
    addAll(plan.export.notes)
}

/** The box on a first import, ticked by default: Daybook-made entries on days Daylio has. Null when there are none. */
fun removeLine(plan: ImportPlan): String? = when {
    !plan.first || plan.daybookOnDaylioDays == 0 -> null
    plan.daybookOnDaylioDays == 1 -> "1 entry you made in Daybook is on a day Daylio already has. Remove it."
    else -> "${grouped(plan.daybookOnDaylioDays)} entries you made in Daybook are on days Daylio already has. Remove them."
}

/** The result, shown until dismissed: "Added 2,888 entries over 2,866 days. 2,049 days in a row to Sep 25." */
fun importDone(plan: ImportPlan, today: LocalDate): String {
    val streak = streakWords(plan, today)?.let { " $it." }.orEmpty()
    if (plan.first) {
        val removed = if (plan.removedDaybook > 0) " Removed ${countOf(plan.removedDaybook, "entry", "entries")} made in Daybook." else ""
        return "Added ${countOf(plan.entries, "entry", "entries")} over ${countOf(plan.days, "day")}.$removed$streak"
    }
    val parts = listOfNotNull(
        countOf(plan.newDays, "new day").takeIf { plan.newDays > 0 },
        countOf(plan.changedDays, "changed day").takeIf { plan.changedDays > 0 },
        (countOf(plan.removedDays, "day") + " removed").takeIf { plan.removedDays > 0 },
    )
    return (if (parts.isEmpty()) "Updated." else "Updated: ${parts.joinToString(", ")}.") + streak
}

/** Settings → Mood's row: "Bring in Daylio history", or after an import "Brought in Sep 26 · Pick a newer export to update". */
fun importRowDetail(importedAt: Long?, today: LocalDate, zone: TimeZone): String? =
    importedAt?.let { "Brought in ${shortDate(localDayOf(it, zone), today)} · Pick a newer export to update" }

/** "2,888" */
fun grouped(n: Int): String {
    val digits = kotlin.math.abs(n).toString()
    val withCommas = digits.reversed().chunked(3).joinToString(",").reversed()
    return if (n < 0) "-$withCommas" else withCommas
}

/** "1 entry", "2,888 entries". */
fun countOf(n: Int, noun: String, plural: String = "${noun}s"): String = if (n == 1) "1 $noun" else "${grouped(n)} $plural"

internal fun localDayOf(epochMillis: Long, zone: TimeZone): LocalDate = Instant.fromEpochMilliseconds(epochMillis).toLocalDateTime(zone).date

/** "Sep 26", with the year when it isn't this year's: "Sep 26 2025". Month and day never break across lines. */
internal fun shortDate(date: LocalDate, today: LocalDate): String = monthDay(date) + if (date.year == today.year) "" else " ${date.year}"

/** "Mar 1 2018". */
private fun longDate(date: LocalDate): String = "${monthDay(date)} ${date.year}"

private fun monthDay(date: LocalDate) = "${date.month.name.take(3).lowercase().replaceFirstChar { it.uppercase() }}\u00A0${date.day}"
