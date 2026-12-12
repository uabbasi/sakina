package io.abbasi.daybook.mood.ui

import android.accessibilityservice.AccessibilityService
import android.content.Context
import androidx.test.platform.app.InstrumentationRegistry
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.click
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.espresso.Espresso
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodRepository
import io.abbasi.daybook.mood.MoodSettings
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.hashedUid
import java.io.File
import kotlin.time.Clock
import kotlin.time.Instant
import kotlinx.coroutines.runBlocking
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.data.MyFastingAppDatabase

/**
 * The MOOD tab and the entry sheet against an in-memory database and a fixed clock (Wed Oct 14 2026, 9:41 PM in
 * Los Angeles): the 2-tap flow, element bounds before and after each tap (MOOD_SPEC §3.14), the save haptic once and
 * none on activity taps, TalkBack labels, the 3:00 AM rule, several entries a day, editing and the discard question.
 */
@RunWith(AndroidJUnit4::class)
class MoodUiTest {
    @get:Rule
    val compose = createComposeRule()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private lateinit var database: MyFastingAppDatabase
    private lateinit var repository: MoodRepository
    private lateinit var settings: MoodSettings
    private lateinit var viewModel: MoodViewModel
    private lateinit var storeFile: File
    private val zone = TimeZone.of("America/Los_Angeles")
    private var nowMillis = Instant.parse("2026-10-15T04:41:00Z").toEpochMilliseconds()
    private val feedback = CountingFeedback()
    private val sheets = MoodSheets()
    private val reading = hashedUid("activity", "reading")
    private val energy = Scale(uid = "senergy", name = "Energy", type = Scale.TEXT, steps = listOf("Drained", "Low", "OK", "Good", "Full"))

    @Before
    fun setUp() {
        database = Room.inMemoryDatabaseBuilder(context, MyFastingAppDatabase::class.java).build()
        val clock = object : Clock {
            override fun now() = Instant.fromEpochMilliseconds(nowMillis)
        }
        repository = MoodRepository(database.moodDao(), { block -> database.withTransaction { block() } }, clock, { zone })
        storeFile = File(context.cacheDir, "mood-ui-test-${System.nanoTime()}.preferences_pb")
        settings = MoodSettings(PreferenceDataStoreFactory.create(produceFile = { storeFile }))
        runBlocking {
            settings.setEnabled(true)
            repository.ensureDefaultMoods()
            repository.ensureStarterActivities()
        }
        viewModel = MoodViewModel(repository, settings)
    }

    @After
    fun tearDown() {
        database.close()
        storeFile.delete()
    }

    private fun back() {
        // Dispatch Back to the focused sheet even when its dialog owns a separate window.
        val device = InstrumentationRegistry.getInstrumentation().uiAutomation
        assertTrue(device.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK))
        compose.waitForIdle()
    }

    private fun show() {
        compose.setContent {
            CompositionLocalProvider(LocalMoodFeedback provides feedback) {
                val state by viewModel.state.collectAsState()
                state?.let {
                    MoodTab(it, sheets, scrollToTop = 0)
                    MoodSheetHost(sheets, viewModel, it) { _, _, _, _, _ -> }
                }
            }
        }
        compose.waitUntil(5_000) { viewModel.state.value?.loaded == true }
        compose.waitUntil(5_000) { compose.onAllNodesWithTag("today-slot").fetchSemanticsNodes().isNotEmpty() }
        compose.waitForIdle()
    }

    private fun entries(): List<MoodEntry> = runBlocking { database.moodDao().allEntries() }

    private fun waitFor(tag: String) = compose.waitUntil(5_000) { compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }

    private fun openStep2(level: Int = 4) {
        compose.runOnIdle { sheets.show(MoodSheet.New(LocalDate(2026, 10, 14), 21 * 60 + 41, level)) }
        waitFor("save")
        waitFor("cell-$reading")
        compose.waitForIdle() // the sheet has finished sliding up
    }

    /**
     * Every tagged element, by tag, where it's laid out: position and full size, not clipped to what's on screen, so a
     * keyboard sliding up over the list doesn't read as an element changing size.
     */
    private fun bounds(): Map<String, Rect> =
        compose.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.TestTag), useUnmergedTree = true)
            .fetchSemanticsNodes().associate { it.config[SemanticsProperties.TestTag] to Rect(it.positionInRoot, it.size.toSize()) }

    private fun assertNothingMoved(before: Map<String, Rect>, after: Map<String, Rect>, what: String) {
        assertEquals("elements after $what", before.keys, after.keys)
        before.forEach { (tag, rect) -> assertEquals("$tag after $what", rect, after[tag]) }
    }

    @Test
    fun twoTapsFromTheMoodTabSaveAnEntryWithOneClickAndOneSaveHaptic() {
        show()
        compose.onNodeWithContentDescription("good, mood 4 of 5").performClick() // tap 1
        waitFor("save")
        compose.onNodeWithTag("save").performClick() // tap 2

        compose.waitUntil(5_000) { entries().size == 1 }
        val saved = entries().single()
        assertEquals("mood-4", saved.moodUid)
        assertEquals("2026-10-14", saved.date)
        assertEquals(21 * 60 + 41, saved.minuteOfDay)
        compose.waitUntil(5_000) { feedback.saves == 1 }
        compose.waitForIdle()
        assertEquals(1, feedback.clicks)
        assertEquals(1, feedback.saves)
        assertEquals(listOf("Saved, good"), feedback.spoken)
        // The streak line was removed on 2026-09-30.
        compose.onNodeWithText("1 DAY IN A ROW").assertDoesNotExist()
    }

    @Test
    fun tapsInTheSheetMoveNothingAndPlayNoHaptic() {
        runBlocking { database.moodDao().upsertScales(listOf(energy)) }
        show()
        openStep2()
        compose.waitForIdle()

        var before = bounds()
        compose.onNodeWithTag("cell-$reading").performClick()
        compose.waitForIdle()
        var after = bounds()
        assertNothingMoved(before, after, "an activity tap")

        before = after
        compose.onNodeWithContentDescription("Energy, OK, 3 of 5").performClick()
        compose.waitForIdle()
        after = bounds()
        assertNothingMoved(before, after, "a scale box")

        before = after
        compose.onNodeWithContentDescription("More").performClick()
        compose.onNodeWithText("Favorite").performClick()
        compose.waitForIdle()
        after = bounds()
        assertNothingMoved(before, after, "Favorite")

        // + TITLE turns into the field in the same line. The keyboard may come up and push SAVE, so this checks the
        // slot's height and that the note stays the same distance below it. The form is a lazy list: scroll to it first.
        compose.onNodeWithTag("entry-form").performScrollToNode(hasTestTag("title-slot"))
        compose.waitForIdle()
        before = bounds()
        compose.onNodeWithText("TITLE").performClick()
        compose.waitForIdle()
        after = bounds()
        assertEquals(before.getValue("title-slot").height, after.getValue("title-slot").height)
        assertEquals(
            before.getValue("note-field").top - before.getValue("title-slot").top,
            after.getValue("note-field").top - after.getValue("title-slot").top,
        )

        assertEquals(0, feedback.clicks)
        assertEquals(0, feedback.saves)
        Espresso.closeSoftKeyboard()
        compose.waitForIdle()
        compose.onNodeWithTag("save").performClick()
        compose.waitUntil(5_000) { entries().size == 1 }
        compose.waitForIdle()
        val saved = entries().single()
        assertEquals(setOf(reading), saved.activityUids)
        assertEquals(mapOf(energy.uid to 3), saved.scaleValues)
        assertEquals(true, saved.favorite)
        assertEquals(1, feedback.saves)
    }

    @Test
    fun everyChangeInTheFormSurvivesTheNextOne() {
        runBlocking { database.moodDao().upsertScales(listOf(energy)) }
        show()
        openStep2()
        val (family, work, tired) = listOf("family", "work", "tired").map { hashedUid("activity", it) }
        // Cells built when step 2 opened, each tapped after other changes.
        compose.onNodeWithTag("cell-$family").performClick()
        compose.onNodeWithTag("cell-$reading").performClick()
        compose.onNodeWithContentDescription("Energy, Low, 2 of 5").performClick()
        compose.onNodeWithTag("cell-$work").performClick()
        compose.onNodeWithTag("entry-form").performScrollToNode(hasTestTag("note-field"))
        compose.onNodeWithTag("note-field").performTextInput("hello world")
        Espresso.closeSoftKeyboard()
        compose.onNodeWithTag("entry-form").performScrollToNode(hasTestTag("cell-$tired"))
        compose.onNodeWithTag("cell-$tired").performClick()
        compose.onNodeWithTag("save").performClick()

        compose.waitUntil(5_000) { entries().size == 1 }
        val saved = entries().single()
        assertEquals(setOf(family, reading, work, tired), saved.activityUids)
        assertEquals(mapOf(energy.uid to 2), saved.scaleValues)
        assertEquals("hello world", saved.noteHtml)
    }

    @Test
    fun everyFaceOnTheMoodTabTakesAFingerTapAndSoDoesAddAnother() {
        show()
        // A finger on each face's circle, through the same hit testing as a real touch.
        (5 downTo 1).forEach { level ->
            compose.onNodeWithTag("face-$level").performTouchInput { click(Offset(width / 2f, 22.dp.toPx())) }
            waitFor("save")
            val name = listOf("awful", "bad", "meh", "good", "rad")[level - 1]
            compose.onNode(hasContentDescription("$name, mood $level of 5") and hasAnyAncestor(hasTestTag("sheet-header"))).assertExists()
            back() // only a face picked: it just closes
            compose.waitUntil(5_000) { compose.onAllNodesWithTag("save").fetchSemanticsNodes().isEmpty() }
        }
        assertEquals(5, feedback.clicks)

        runBlocking { repository.saveEntry(MoodEntry(uid = "", date = "2026-10-14", minuteOfDay = 20 * 60, moodUid = "mood-4")) }
        compose.waitUntil(5_000) { compose.onAllNodesWithText("ADD ANOTHER").fetchSemanticsNodes().isNotEmpty() }
        compose.waitForIdle()
        compose.onNodeWithText("ADD ANOTHER").performTouchInput { click(center) }
        compose.waitUntil(5_000) { compose.onAllNodesWithText("How's your day?").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun theTodaySlotAndTheListKeepTheirPlacesWhenTodayGetsAnEntry() {
        runBlocking { repository.saveEntry(MoodEntry(uid = "", date = "2026-10-13", minuteOfDay = 1260, moodUid = "mood-3")) }
        show()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("TUE").fetchSemanticsNodes().isNotEmpty() }
        val before = bounds().filterKeys { it == "today-slot" || it.startsWith("entry-") }

        compose.onNodeWithContentDescription("rad, mood 5 of 5").performClick()
        waitFor("save")
        compose.onNodeWithTag("save").performClick()
        compose.waitUntil(5_000) { entries().size == 2 }
        compose.waitUntil(5_000) { compose.onAllNodesWithTag("save").fetchSemanticsNodes().isEmpty() }
        compose.waitForIdle()

        val after = bounds().filterKeys { it == "today-slot" || it.startsWith("entry-") }
        assertNothingMoved(before, after, "saving from the MOOD tab")
    }

    @Test
    fun talkBackHearsFacesActivitiesAndScaleBoxes() {
        runBlocking { database.moodDao().upsertScales(listOf(energy)) }
        show()
        listOf("rad" to 5, "good" to 4, "meh" to 3, "bad" to 2, "awful" to 1).forEach { (name, level) ->
            compose.onNodeWithContentDescription("$name, mood $level of 5").assertExists()
        }
        openStep2()
        val cell = compose.onNodeWithTag("cell-$reading")
        cell.assert(SemanticsMatcher.expectValue(SemanticsProperties.ToggleableState, ToggleableState.Off))
        cell.performClick()
        cell.assert(SemanticsMatcher.expectValue(SemanticsProperties.ToggleableState, ToggleableState.On))
        compose.onNodeWithContentDescription("Energy, OK, 3 of 5").assertExists()
        compose.onNodeWithContentDescription("Energy, Full, 5 of 5").assertExists()
    }

    @Test
    fun beforeThreeAmTheFacesAskAboutAnEmptyYesterdayAndSaveThere() {
        nowMillis = Instant.parse("2026-10-15T08:30:00Z").toEpochMilliseconds() // Thu Oct 15, 1:30 AM
        show()
        compose.onNodeWithText("HOW WAS YESTERDAY").assertExists()
        compose.onNodeWithContentDescription("meh, mood 3 of 5").performClick()
        waitFor("save")
        compose.onNodeWithText("Yesterday · 11:59 PM").assertExists()
        compose.onNodeWithTag("save").performClick()
        compose.waitUntil(5_000) { entries().size == 1 }
        assertEquals("2026-10-14" to 1439, entries().single().let { it.date to it.minuteOfDay })
    }

    @Test
    fun severalEntriesADayShowAsACountAndEachOpensItsEdit() {
        runBlocking {
            repository.saveEntry(MoodEntry(uid = "", date = "2026-10-14", minuteOfDay = 9 * 60, moodUid = "mood-2"))
            repository.saveEntry(MoodEntry(uid = "", date = "2026-10-14", minuteOfDay = 20 * 60, moodUid = "mood-4", noteHtml = "Walked after dinner."))
        }
        show()
        compose.onNodeWithText("2 entries today").assertExists()
        compose.onNodeWithText("8:00 PM").performClick() // the latest, as the summary
        compose.waitUntil(5_000) { compose.onAllNodesWithText("9:00 AM").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("9:00 AM").performClick() // the day sheet's earlier entry
        waitFor("save")

        // Back to the faces from the header, a new face, and SAVE: the edit keeps the entry's uid and time.
        compose.onAllNodesWithContentDescription("bad, mood 2 of 5").onFirst().performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithTag("face-5").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("face-5").performClick()
        waitFor("save")
        compose.onNodeWithTag("save").performClick()
        compose.waitUntil(5_000) { entries().any { it.minuteOfDay == 9 * 60 && it.moodUid == "mood-5" } }
        assertEquals(setOf("mood-5", "mood-4"), entries().map { it.moodUid }.toSet())
        assertEquals(2, entries().size)
    }

    @Test
    fun closingAsksFirstOnlyWhenMoreThanAFaceWasPicked() {
        show()
        Espresso.closeSoftKeyboard() // Back must reach the sheet, not a keyboard left up by the test before
        openStep2()
        back()
        compose.waitUntil(5_000) { compose.onAllNodesWithTag("save").fetchSemanticsNodes().isEmpty() }
        compose.onAllNodesWithText("Discard this entry?").assertCountEquals(0)

        openStep2()
        compose.onNodeWithTag("cell-$reading").performClick()
        back()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Discard this entry?").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Keep editing").performClick()
        compose.onNodeWithTag("save").assertExists()
        back()
        compose.onNodeWithText("Discard").performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithTag("save").fetchSemanticsNodes().isEmpty() }
        assertEquals(emptyList<MoodEntry>(), entries())
    }

    private class CountingFeedback : MoodFeedback {
        @Volatile var clicks = 0
        @Volatile var saves = 0
        val spoken: MutableList<String> = java.util.Collections.synchronizedList(mutableListOf())
        override fun faceClick() {
            clicks++
        }
        override fun saved() {
            saves++
        }
        override fun announce(text: String) {
            spoken += text
        }
    }
}
