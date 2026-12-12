package org.myfastingapp.app

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.myfastingapp.app.backup.BackupCopy
import org.myfastingapp.app.backup.BackupListing
import org.myfastingapp.app.backup.BackupProblem
import org.myfastingapp.app.backup.BackupState
import org.myfastingapp.app.backup.CopyPick
import org.myfastingapp.app.backup.InstallBackups
import org.myfastingapp.app.backup.InstallId
import org.myfastingapp.app.backup.OfferCase
import org.myfastingapp.app.backup.UploadResult
import org.myfastingapp.app.backup.after
import org.myfastingapp.app.backup.afterBackup
import org.myfastingapp.app.backup.backupStatusLines
import org.myfastingapp.app.backup.changed
import org.myfastingapp.app.backup.considerOffer
import org.myfastingapp.app.backup.copyLine
import org.myfastingapp.app.backup.installRowLines
import org.myfastingapp.app.backup.offerCase
import org.myfastingapp.app.backup.parseListing
import org.myfastingapp.app.backup.unsentLine
import org.myfastingapp.app.backup.uploadResult
import org.myfastingapp.app.backup.uploadsStopped
import java.io.File
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset

class BackupRulesTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val zone: ZoneId = ZoneOffset.UTC
    private val h = 60 * 60 * 1_000L
    private val now = LocalDateTime.of(2026, 10, 14, 9, 0).toInstant(ZoneOffset.UTC).toEpochMilli()
    private val me = "11111111-1111-4111-8111-111111111111"
    private val oldPixel = "22222222-2222-4222-8222-222222222222"
    private val iphone = "33333333-3333-4333-8333-333333333333"

    // ---------------------------------------------------------------- Install ID

    @Test
    fun installIdIsMadeOnceAndReadFromItsFile() {
        val dir = folder.newFolder()
        val id = InstallId.read(dir)

        assertEquals(id, InstallId.read(dir))
        assertEquals(id, File(dir, "install-id").readText())
        assertTrue(Regex("[0-9a-f-]{36}").matches(id))
    }

    @Test
    fun aMissingOrDamagedIdFileMeansANewInstall() {
        val dir = folder.newFolder()
        val id = InstallId.read(dir)
        File(dir, "install-id").writeText("not a uuid")

        val next = InstallId.read(dir)

        assertNotEquals(id, next)
        assertNotEquals(next, InstallId.renew(dir))
    }

    // ---------------------------------------------------------------- Responses

    @Test
    fun responsesMapToTheTable() {
        assertEquals(UploadResult.Saved("first@example.test"), uploadResult(200, """{"name":"2026-10-14","login":"first@example.test"}"""))
        assertEquals(
            UploadResult.WrongLogin("second@example.test", "first@example.test"),
            uploadResult(409, """{"error":"wrong_login","boundTo":"second@example.test","login":"first@example.test"}"""),
        )
        assertEquals(UploadResult.NotEnrolled("first@example.test"), uploadResult(403, """{"error":"not_enrolled","login":"first@example.test"}"""))
        assertEquals(UploadResult.ServerProblem(507), uploadResult(507, """{"error":"server_storage"}"""))
        assertEquals(UploadResult.ServerProblem(502), uploadResult(502, "<html>bad gateway</html>"))
        assertEquals(UploadResult.Refused(422, "empty"), uploadResult(422, """{"error":"empty"}"""))
        assertEquals(UploadResult.Refused(400, "bad_install"), uploadResult(400, """{"error":"bad_install"}"""))
    }

    @Test
    fun aSuccessSavesTheTimeTheLoginAndThisInstall() {
        val state = BackupState(problem = BackupProblem.Unreachable).changed(me, now - 2 * h)

        val saved = state.after(UploadResult.Saved("first@example.test"), me, snapshotAt = now, lastChangeAt = now - 2 * h)

        assertEquals(BackupState(install = me, okAt = now, login = "first@example.test"), saved)
    }

    @Test
    fun aChangeAfterTheSnapshotStaysUnsent() {
        val state = BackupState(install = me).changed(me, now - 2 * h)

        val saved = state.after(UploadResult.Saved(null), me, snapshotAt = now - h, lastChangeAt = now - 30_000L)

        // The change from 2 h ago went with this upload; the one from 30 s ago didn't.
        assertEquals(now - 30_000L, saved.unsentSince)
    }

    @Test
    fun aFailureBeforeAnySuccessStartsTheUnsentClock() {
        // The Pixel after installRelease: its data was there before the first upload, and the first uploads fail.
        val failed = BackupState().after(UploadResult.Unreachable, me, snapshotAt = now - 30 * h, lastChangeAt = null)
            .after(UploadResult.ServerProblem(502), me, snapshotAt = now - h, lastChangeAt = null)

        assertEquals(now - 30 * h, failed.unsentSince)
        assertEquals("Not backed up yet. Open Tailscale and sign in.", unsentLine(failed, me, now, zone))
        val backedUpBefore = BackupState(install = me, okAt = now - 40 * h)
        assertNull(backedUpBefore.after(UploadResult.Unreachable, me, snapshotAt = now - 30 * h, lastChangeAt = null).unsentSince)
    }

    @Test
    fun wrongLoginStopsAutomaticUploadsUntilASuccess() {
        val stopped = BackupState().after(UploadResult.WrongLogin("second@example.test", "first@example.test"), me, now, null)

        assertTrue(stopped.uploadsStopped(me))
        assertFalse(stopped.uploadsStopped(oldPixel))
        assertFalse(stopped.after(UploadResult.Saved(null), me, now, null).uploadsStopped(me))
        val lines = backupStatusLines(stopped, me, now, zone)
        assertEquals("Daybook can't back up. Contact your backup administrator.", lines.alert)
        assertEquals("backs up as second@example.test, Tailscale is first@example.test", lines.small)
    }

    @Test
    fun aRefusedLoginDoesNotRewriteWhoTheLastBackupWasAs() {
        val backedUp = BackupState(install = me, okAt = now - 3 * h, login = "first@example.test", unsentSince = now - 30 * h)

        listOf(UploadResult.NotEnrolled("guest@example.test"), UploadResult.WrongLogin("first@example.test", "guest@example.test")).forEach { refused ->
            val after = backedUp.after(refused, me, now, null)
            assertEquals("Backed up 3 h ago as first@example.test.", backupStatusLines(after, me, now, zone).line)
            assertTrue(unsentLine(after, me, now, zone)!!.endsWith("sign in as first@example.test."))
        }
    }

    @Test
    fun otherProblemsHaveTheirLines() {
        fun alert(result: UploadResult, before: BackupState = BackupState()) = backupStatusLines(before.after(result, me, now, null), me, now, zone).alert

        assertEquals("This phone is signed in as first@example.test, which isn't set up for backup. Ask your backup administrator.", alert(UploadResult.NotEnrolled("first@example.test")))
        assertEquals("Home server problem. Your data is safe on this phone.", alert(UploadResult.ServerProblem(507)))
        assertEquals("Can't reach the home server. Open Tailscale and check it's on.", alert(UploadResult.Unreachable))
        val backedUp = BackupState(install = me, okAt = now - 3 * h, login = "first@example.test")
        assertEquals("Can't reach the home server. Open Tailscale and sign in as first@example.test.", alert(UploadResult.Unreachable, backedUp))
        val refused = backupStatusLines(BackupState().after(UploadResult.Refused(422, "empty"), me, now, null), me, now, zone)
        // The status stays in the saved state; the screen gets words.
        assertEquals("Last try: the server couldn't use the backup.", refused.small)
    }

    // ---------------------------------------------------------------- Status lines

    @Test
    fun statusLineSaysWhenAndAsWhom() {
        val state = BackupState(install = me, okAt = now - 3 * h - 60_000L, login = "first@example.test")

        assertEquals("Backed up 3 h ago as first@example.test.", backupStatusLines(state, me, now, zone).line)
        assertEquals("Backed up just now as first@example.test.", backupStatusLines(state.copy(okAt = now - 5_000L), me, now, zone).line)
        assertEquals("Backed up 12 min ago as first@example.test.", backupStatusLines(state.copy(okAt = now - 12 * 60_000L), me, now, zone).line)
        assertEquals("Backed up 3 days ago as first@example.test.", backupStatusLines(state.copy(okAt = now - 75 * h), me, now, zone).line)
        assertNull(backupStatusLines(state, me, now, zone).alert)
    }

    @Test
    fun aStatusSavedByAnotherInstallIsNotBackedUpYet() {
        val oldPhones = BackupState(install = oldPixel, okAt = now - h, login = "first@example.test", problem = BackupProblem.Server, unsentSince = now - 50 * h)

        val lines = backupStatusLines(oldPhones, me, now, zone)

        assertEquals("Not backed up yet.", lines.line)
        assertNull(lines.alert)
        assertNull(unsentLine(oldPhones, me, now, zone))
    }

    @Test
    fun aSuccessInTheFutureCountsAsNotBackedUp() {
        val state = BackupState(install = me, okAt = now + 5 * h, login = "first@example.test")

        assertEquals("Not backed up yet.", backupStatusLines(state, me, now, zone).line)
    }

    @Test
    fun unsentChangesShowAfterADay() {
        val okAt = LocalDateTime.of(2026, 10, 12, 20, 0).toInstant(ZoneOffset.UTC).toEpochMilli()
        val state = BackupState(install = me, okAt = okAt, login = "first@example.test", unsentSince = now - 23 * h)

        assertNull(unsentLine(state, me, now, zone))
        val late = state.copy(unsentSince = now - 25 * h, problem = BackupProblem.Unreachable)
        val expected = "Not backed up since Oct 12. Open Tailscale and sign in as first@example.test."
        assertEquals(expected, unsentLine(late, me, now, zone))
        assertEquals(expected, backupStatusLines(late, me, now, zone).alert)
    }

    // ---------------------------------------------------------------- The Bring back sheet

    @Test
    fun whenTheSheetIsConsidered() {
        val settled = BackupState(offerAnsweredFor = me)

        assertEquals(OfferCase.Unsettled, offerCase(BackupState(), me, phoneEmpty = false, now = now))
        // After an iCloud restore or a Pixel transfer the settings hold the old phone's ID: still unsettled.
        assertEquals(OfferCase.Unsettled, offerCase(BackupState(offerAnsweredFor = oldPixel), me, phoneEmpty = false, now = now))
        assertNull(offerCase(settled, me, phoneEmpty = false, now = now))
        assertEquals(OfferCase.Empty, offerCase(settled, me, phoneEmpty = true, now = now))
    }

    @Test
    fun notNowOnAnEmptyPhoneStaysQuietForADay() {
        val answered = BackupState(offerAnsweredFor = me, notNowAt = now - 23 * h)

        assertNull(offerCase(answered, me, phoneEmpty = true, now = now))
        assertEquals(OfferCase.Empty, offerCase(answered.copy(notNowAt = now - 25 * h), me, phoneEmpty = true, now = now))
    }

    @Test
    fun nothingToOfferSettlesTheQuestion() = runTest {
        var settled = 0
        val listing = BackupListing("first@example.test", listOf(install(me, copy("2026-10-13", 3, 1, "android"))))

        val offer = considerOffer(BackupState(), me, phoneEmpty = false, now = now, platform = "android", list = { listing }) { settled++ }

        assertNull(offer) // case (a) offers other installs only
        assertEquals(1, settled)
    }

    @Test
    fun noAnswerFromTheServerMeansAskAgainLater() = runTest {
        var settled = 0
        var asked = 0

        assertNull(considerOffer(BackupState(), me, false, now, "android", list = { asked++; null }) { settled++ })
        assertNull(considerOffer(BackupState(offerAnsweredFor = me), me, false, now, "android", list = { asked++; null }) { settled++ })

        assertEquals(1, asked) // a settled phone with data doesn't ask
        assertEquals(0, settled)
    }

    @Test
    fun anEmptyPhoneIsOfferedItsOwnNewestCopyWithData() = runTest {
        val listing = BackupListing(
            "first@example.test",
            listOf(
                install(iphone, copy("2026-10-13", 400, 150, "ios")),
                install(me, copy("2026-10-14", 0, 0, "android"), copy("2026-10-13", 12, 4, "android"), copy("2026-10-12", 11, 4, "android")),
            ),
        )

        val offer = considerOffer(BackupState(offerAnsweredFor = me), me, true, now, "android", list = { listing }) {}!!

        assertEquals(listOf(iphone, me), offer.rows.map { it.id })
        assertEquals(CopyPick(me, "2026-10-13"), offer.preselected)
        assertFalse(offer.fullList)
    }

    @Test
    fun theSamePlatformIsPreselectedFirst() = runTest {
        val listing = BackupListing(
            "first@example.test",
            listOf(
                install(iphone, copy("2026-10-13", 400, 150, "ios")),
                install(oldPixel, copy("2026-10-01", 30, 10, "android")),
                install("44444444-4444-4444-8444-444444444444", copy("2026-09-01", 29, 10, "android")),
            ),
        )

        val offer = considerOffer(BackupState(), me, true, now, "android", list = { listing }) {}!!

        assertEquals(CopyPick(oldPixel, "2026-10-01"), offer.preselected)
        assertEquals(CopyPick(iphone, "2026-10-13"), considerOffer(BackupState(), me, true, now, "ios", list = { listing }) {}!!.preselected)
    }

    // ---------------------------------------------------------------- Rows

    @Test
    fun rowsReadLikeThePlan() {
        val row = InstallBackups(iphone, JsonPrimitive("2026-09-30"), listOf(copy("2026-10-12", 342, 118, "ios"), copy("2026-10-11", 340, 118, "ios")))

        val (title, detail) = installRowLines(row, now, zone)

        assertEquals("iPhone · since Sep 30 · last backup Oct 12 · 342 fasts, 118 weigh-ins", "$title · $detail")
        val saved = LocalDateTime.of(2026, 10, 12, 14, 32).toInstant(ZoneOffset.UTC).toEpochMilli()
        assertEquals("Oct 12, 2:32 PM · 342 fasts, 118 weigh-ins", copyLine(copy("2026-10-12", 342, 118, "ios").copy(savedAt = saved), now, zone))
    }

    @Test
    fun aFileFromElsewhereIsItsOwnRowWithItsYear() {
        val row = InstallBackups(oldPixel, JsonPrimitive("2023-11-30"), listOf(BackupCopy("2023-11-30", sessions = 688, weights = 418, device = "From file")))

        val (title, detail) = installRowLines(row, now, zone)

        assertEquals("From file", title)
        assertEquals("last backup Nov 30, 2023 · 688 fasts, 418 weigh-ins", detail)
    }

    @Test
    fun aFileOfDefinitionsOnlySaysWhatItHolds() {
        // The owner's activities from elsewhere: no fasts, weigh-ins or mood entries (owner feedback, MOOD2).
        val row = InstallBackups(oldPixel, JsonPrimitive("2026-09-29"), listOf(BackupCopy("2026-09-29", activities = 243, groups = 12, device = "From file")))

        assertEquals("last backup Sep 29 · 243 activities in 12 groups", installRowLines(row, now, zone).second)
        assertEquals("Sep 29 · 243 activities in 12 groups", copyLine(row.backups.single(), now, zone))
        // An older receiver sends no definition counts: the row reads as before.
        assertEquals("Sep 29 · 0 fasts, 0 weigh-ins", copyLine(BackupCopy("2026-09-29"), now, zone))
    }

    @Test
    fun listingParsesTheReceiversShape() {
        val listing = parseListing(
            """
            {"login":"first@example.test","installs":[
              {"id":"$me","first":"2026-09-30","backups":[
                {"name":"2026-10-14","savedAt":1760400000000,"bytes":900,"sessions":3,"weights":1,"platform":"android","device":"Pixel 10 Pro","appVersion":"1.2.0 (4)","extra":true},
                {"name":"2026-10-13-143210","savedAt":1760300000000,"bytes":800,"sessions":null,"weights":null,"platform":null,"device":null,"appVersion":null}]},
              {"id":"sandbox","first":"2026-10-01","backups":[]},
              {"id":"$iphone","first":"2026-10-01","backups":[{"name":"../../etc","sessions":1,"weights":1}]}]}
            """.trimIndent(),
        )

        assertEquals("first@example.test", listing.login)
        assertEquals(listOf(me, iphone), listing.installs.map { it.id })
        assertEquals(listOf(4, 0), listing.installs[0].backups.map { it.entries })
        assertTrue(listing.installs[1].backups.isEmpty())
    }

    // ---------------------------------------------------------------- Back up first

    @Test
    fun deleteLocalDataRefusesWhenTheUploadFails() = runTest {
        val done = mutableListOf<String>()

        val deleted = afterBackup(true, upload = { done += "upload"; false }) { done += "new id"; done += "wipe" }

        assertFalse(deleted)
        assertEquals(listOf("upload"), done)
    }

    @Test
    fun deleteLocalDataWritesTheNewIdBeforeWiping() = runTest {
        val dir = folder.newFolder()
        val before = InstallId.read(dir)
        val done = mutableListOf<String>()

        val deleted = afterBackup(true, upload = { done += "upload"; true }) {
            InstallId.renew(dir)
            done += "new id"
            done += "wipe"
        }

        assertTrue(deleted)
        assertEquals(listOf("upload", "new id", "wipe"), done)
        assertNotEquals(before, InstallId.read(dir))
    }

    @Test
    fun anEmptyPhoneNeedsNoUploadFirst() = runTest {
        var uploads = 0

        assertTrue(afterBackup(false, upload = { uploads++; false }) {})
        assertEquals(0, uploads)
    }

    private fun install(id: String, vararg copies: BackupCopy) = InstallBackups(id, JsonPrimitive(copies.last().name.take(10)), copies.toList())

    private fun copy(name: String, sessions: Int, weights: Int, platform: String) =
        BackupCopy(name, sessions = sessions, weights = weights, platform = platform)
}
