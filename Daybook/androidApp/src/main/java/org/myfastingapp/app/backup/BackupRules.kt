package org.myfastingapp.app.backup

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// The home-server backup rules from docs/FAMILY_PLAN.md, "Rules the app follows", "Restore" and "What people see".
// Plain Kotlin over plain values, so each has a JVM test.

private const val HOUR = 60 * 60 * 1_000L
private const val DAY = 24 * HOUR

/** The backup record saved on the phone. It belongs to [install]; a record from another install means nothing here. */
data class BackupState(
    val install: String? = null,
    /** The last 200, as the time its snapshot was taken. */
    val okAt: Long? = null,
    /** The Tailscale login of the last 200: the one this install backs up as. A 403 or 409 names its own login in [problem]. */
    val login: String? = null,
    /** The last attempt's failure, cleared by a 200. */
    val problem: BackupProblem? = null,
    /** The first change that isn't on the server yet. */
    val unsentSince: Long? = null,
    val offerAnsweredFor: String? = null,
    val notNowAt: Long? = null,
)

sealed interface BackupProblem {
    data class WrongLogin(val boundTo: String, val login: String) : BackupProblem
    data class NotEnrolled(val login: String) : BackupProblem
    data object Server : BackupProblem
    data object Unreachable : BackupProblem
    data class Refused(val detail: String) : BackupProblem
}

fun UploadResult.problem(): BackupProblem? = when (this) {
    is UploadResult.Saved -> null
    is UploadResult.WrongLogin -> BackupProblem.WrongLogin(boundTo, login)
    is UploadResult.NotEnrolled -> BackupProblem.NotEnrolled(login)
    is UploadResult.ServerProblem -> BackupProblem.Server
    UploadResult.Unreachable -> BackupProblem.Unreachable
    is UploadResult.Refused -> BackupProblem.Refused("$code ${error.ifBlank { "error" }}".trim())
}

/** The record after an upload whose snapshot was taken at [snapshotAt]. */
fun BackupState.after(result: UploadResult, installId: String, snapshotAt: Long, lastChangeAt: Long?): BackupState {
    val mine = if (install == installId) this else BackupState(offerAnsweredFor = offerAnsweredFor, notNowAt = notNowAt)
    return if (result is UploadResult.Saved) {
        // A change made after the snapshot is still unsent; the ones before it went with this upload.
        val sentAll = lastChangeAt == null || lastChangeAt <= snapshotAt
        val login = result.login?.takeIf { it.isNotBlank() } ?: mine.login
        mine.copy(install = installId, okAt = snapshotAt, login = login, problem = null, unsentSince = if (sentAll) null else lastChangeAt)
    } else {
        // Before this install's first success everything on the phone is unsent, including what was there at launch.
        val unsentSince = mine.unsentSince ?: snapshotAt.takeIf { mine.okAt == null }
        mine.copy(install = installId, problem = result.problem(), unsentSince = unsentSince)
    }
}

/** A change was made at [now]: the record now has something unsent. */
fun BackupState.changed(installId: String, now: Long): BackupState {
    val mine = if (install == installId) this else BackupState(offerAnsweredFor = offerAnsweredFor, notNowAt = notNowAt)
    return mine.copy(install = installId, unsentSince = mine.unsentSince ?: now)
}

/** Automatic uploads stop after a 409 until someone taps Back up now (it means the folder belongs to another login). */
fun BackupState.uploadsStopped(installId: String) = install == installId && problem is BackupProblem.WrongLogin

/** What Settings shows: [line] always; [alert] beside an orange bar; [small] under it in small text. */
data class BackupStatusLines(val line: String, val alert: String?, val small: String?)

fun backupStatusLines(state: BackupState, installId: String, now: Long, zone: ZoneId = ZoneId.systemDefault()): BackupStatusLines {
    // A record from another install is an old phone's (settings carried over), not this one's.
    val mine = if (state.install == installId) state else BackupState()
    val okAt = mine.okAt?.takeIf { it <= now } // a success "in the future" means a wrong clock, not a backup
    val login = mine.login
    val line = when {
        okAt == null -> "Not backed up yet."
        else -> "Backed up ${ago(now - okAt)}" + (login?.let { " as $it." } ?: ".")
    }
    val unsent = unsentLine(state, installId, now, zone)
    return when (val problem = mine.problem) {
        is BackupProblem.WrongLogin -> BackupStatusLines(
            line,
            "Daybook can't back up. Contact your backup administrator.",
            "backs up as ${problem.boundTo}, Tailscale is ${problem.login}",
        )
        is BackupProblem.NotEnrolled -> BackupStatusLines(line, notEnrolled(problem.login), null)
        BackupProblem.Server -> BackupStatusLines(line, SERVER_PROBLEM, null)
        BackupProblem.Unreachable -> BackupStatusLines(line, unsent ?: unreachable(okAt != null, login), null)
        is BackupProblem.Refused -> BackupStatusLines(line, unsent, "Last try: ${refusedWords(problem.detail)}")
        null -> BackupStatusLines(line, unsent, null)
    }
}

/** The "Last try" line in words: the HTTP status and the server's own error text stay in the saved state, not on screen. */
internal fun refusedWords(detail: String): String = when (detail.substringBefore(' ').toIntOrNull()) {
    401, 403 -> "this phone isn't allowed to back up."
    413 -> "the backup was too big for the server."
    in 400..499 -> "the server couldn't use the backup."
    else -> "the server had a problem."
}

const val SERVER_PROBLEM = "Home server problem. Your data is safe on this phone."

fun notEnrolled(login: String) = "This phone is signed in as $login, which isn't set up for backup. Ask your backup administrator."

/** "Can't reach the home server. Open Tailscale and sign in as …", or before any success, "… and check it's on." */
fun unreachable(everBackedUp: Boolean, login: String?): String = when {
    !everBackedUp -> "Can't reach the home server. Open Tailscale and check it's on."
    login != null -> "Can't reach the home server. Open Tailscale and sign in as $login."
    else -> "Can't reach the home server. Open Tailscale and sign in."
}

/** Today and Settings: when a change more than 24 h old still isn't on the server. */
fun unsentLine(state: BackupState, installId: String, now: Long, zone: ZoneId = ZoneId.systemDefault()): String? {
    if (state.install != installId) return null
    val since = state.unsentSince ?: return null
    if (now - since <= DAY) return null
    val lastOk = state.okAt?.takeIf { it <= now }
    val signIn = state.login?.let { "Open Tailscale and sign in as $it." } ?: "Open Tailscale and sign in."
    return if (lastOk == null) "Not backed up yet. $signIn" else "Not backed up since ${shortDate(lastOk, now, zone)}. $signIn"
}

private fun ago(millis: Long): String = when {
    millis < 60_000L -> "just now"
    millis < HOUR -> "${millis / 60_000L} min ago"
    millis < 2 * DAY -> "${millis / HOUR} h ago"
    else -> "${millis / DAY} days ago"
}

// ------------------------------------------------------------ When the Bring back sheet appears

enum class OfferCase {
    /** (a) This install hasn't settled the question yet. */
    Unsettled,

    /** (b) The phone is empty, and Not now wasn't tapped in the last 24 h. Also offers this install's own copies. */
    Empty,
}

/** Whether to consider the sheet at all, before asking the server. */
fun offerCase(state: BackupState, installId: String, phoneEmpty: Boolean, now: Long): OfferCase? {
    val notNowAt = state.notNowAt
    return when {
        phoneEmpty && (notNowAt == null || now - notNowAt >= DAY || notNowAt > now) -> OfferCase.Empty
        state.offerAnsweredFor != installId -> OfferCase.Unsettled
        else -> null
    }
}

/** The installs worth offering: those with data, and this install's own only in case (b). */
fun offerRows(listing: BackupListing, installId: String, case: OfferCase): List<InstallBackups> =
    listing.installs.filter { (case == OfferCase.Empty || it.id != installId) && it.newestWithData != null }

/** One copy of one install. */
data class CopyPick(val install: String, val name: String)

/** The Bring back sheet ([fullList] false: preselected, with Not now), or Settings → Restore (every install). */
data class BackupOffer(
    val login: String,
    val installId: String,
    val rows: List<InstallBackups>,
    val preselected: CopyPick?,
    val fullList: Boolean,
)

/**
 * Rule 3 at launch or on return: the sheet to show, or null. It asks the server ([list]) only when [offerCase]
 * says to; only an answer counts, so a failure means asking again next time. With nothing to offer it [settle]s
 * the question, so an old phone is never later offered a newer phone's data.
 */
suspend fun considerOffer(
    state: BackupState,
    installId: String,
    phoneEmpty: Boolean,
    now: Long,
    platform: String,
    list: suspend () -> BackupListing?,
    settle: suspend () -> Unit,
): BackupOffer? {
    val case = offerCase(state, installId, phoneEmpty, now) ?: return null
    val listing = list() ?: return null
    val rows = offerRows(listing, installId, case)
    if (rows.isEmpty()) {
        settle()
        return null
    }
    return BackupOffer(listing.login, installId, rows, preselect(rows, case, installId, platform), fullList = false)
}

/**
 * The row the sheet opens with. In case (b), this install's newest copy with data. Otherwise the same platform
 * first, then the most fasts plus weigh-ins, then the newest; so a phone never defaults to another kind of device.
 */
fun preselect(rows: List<InstallBackups>, case: OfferCase, installId: String, platform: String): CopyPick? {
    if (case == OfferCase.Empty) {
        rows.firstOrNull { it.id == installId }?.newestWithData?.let { return CopyPick(installId, it.name) }
    }
    val best = rows
        .mapNotNull { row -> row.newestWithData?.let { row to it } }
        .sortedWith(
            compareByDescending<Pair<InstallBackups, BackupCopy>> { (_, copy) -> copy.platform == platform }
                .thenByDescending { (_, copy) -> copy.entries }
                .thenByDescending { (_, copy) -> copy.name },
        )
        .firstOrNull() ?: return null
    return CopyPick(best.first.id, best.second.name)
}

// ------------------------------------------------------------ Rows

/** "Android", "iPhone", or for a file from elsewhere its `device` ("From file"). */
fun platformLabel(copy: BackupCopy?): String = when (copy?.platform?.lowercase()) {
    "android" -> "Android"
    "ios" -> "iPhone"
    else -> copy?.device?.takeIf { it.isNotBlank() } ?: "Backup"
}

/** A file placed on the server by hand, with no app's platform (the plan's "A file from elsewhere"). */
fun fromElsewhere(copy: BackupCopy?): Boolean = copy != null && copy.platform?.lowercase() !in setOf("android", "ios")

/** A row's two lines: "Android · since Sep 30" and "last backup Oct 12 · 342 fasts, 118 weigh-ins". */
fun installRowLines(row: InstallBackups, now: Long, zone: ZoneId = ZoneId.systemDefault()): Pair<String, String> {
    val newest = row.newestWithData ?: row.backups.firstOrNull()
    val today = Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    // A file from elsewhere is dated when it was copied, not when its history starts, so it has no "since".
    val since = row.firstDate(zone)?.takeIf { !fromElsewhere(newest) }?.let { " · since ${shortDate(it, today)}" }
    val title = platformLabel(newest) + since.orEmpty()
    val detail = if (newest == null) {
        "no backups yet"
    } else {
        val date = nameDate(newest.name)?.let { shortDate(it, today) } ?: newest.name
        "last backup $date · ${counts(newest)}"
    }
    return title to detail
}

/** One copy in an install's list: "Oct 12, 2:32 PM · 342 fasts, 118 weigh-ins". */
fun copyLine(copy: BackupCopy, now: Long, zone: ZoneId = ZoneId.systemDefault()): String {
    val today = Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    val date = nameDate(copy.name)
    // savedAt is the file's time; a file copied in by hand has a savedAt later than its name's date.
    val saved = copy.savedAt.takeIf { it > 0 }?.let { Instant.ofEpochMilli(it).atZone(zone) }
    val stamp = when {
        date == null -> copy.name
        saved != null && saved.toLocalDate() == date -> "${shortDate(date, today)}, ${saved.format(timeFormatter)}"
        else -> shortDate(date, today)
    }
    return "$stamp · ${counts(copy)}"
}

fun copyDate(copy: BackupCopy, now: Long, zone: ZoneId = ZoneId.systemDefault()): String =
    nameDate(copy.name)?.let { shortDate(it, Instant.ofEpochMilli(now).atZone(zone).toLocalDate()) } ?: copy.name

/**
 * "342 fasts, 118 weigh-ins", then " · 2,888 mood entries" when the copy has any. A copy of mood definitions only (the
 * owner's activities from elsewhere) says what it holds instead: "243 activities in 12 groups".
 */
private fun counts(copy: BackupCopy) = when {
    copy.entries == 0 && copy.activities > 0 -> "${count(copy.activities, "activity", "activities")} in ${count(copy.groups, "group")}"
    else -> "${count(copy.sessions, "fast")}, ${count(copy.weights, "weigh-in")}" +
        if (copy.moodEntries > 0) " · ${count(copy.moodEntries, "mood entry", "mood entries")}" else ""
}

private fun shortDate(millis: Long, now: Long, zone: ZoneId) =
    shortDate(Instant.ofEpochMilli(millis).atZone(zone).toLocalDate(), Instant.ofEpochMilli(now).atZone(zone).toLocalDate())

/** "Oct 12", or "Oct 12, 2023" in another year. */
private fun shortDate(date: LocalDate, today: LocalDate) =
    date.format(if (date.year == today.year) dayFormatter else yearDayFormatter)

private val dayFormatter = DateTimeFormatter.ofPattern("MMM d")
private val yearDayFormatter = DateTimeFormatter.ofPattern("MMM d, yyyy")
private val timeFormatter = DateTimeFormatter.ofPattern("h:mm a")

// ------------------------------------------------------------ Back up first

/**
 * Bring back and Delete local data both back up first: when the phone has rows, [upload] must reach a 200 before
 * [then] runs. False means the upload failed and nothing was touched.
 */
suspend fun afterBackup(phoneHasRows: Boolean, upload: suspend () -> Boolean, then: suspend () -> Unit): Boolean {
    if (phoneHasRows && !upload()) return false
    then()
    return true
}
