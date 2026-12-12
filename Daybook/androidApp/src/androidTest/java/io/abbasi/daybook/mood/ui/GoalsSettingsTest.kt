package io.abbasi.daybook.mood.ui

import android.content.Context
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodRepository
import io.abbasi.daybook.mood.MoodSettings
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.mood.hashedUid
import io.abbasi.daybook.mood.isEnded
import java.io.File
import kotlin.time.Clock
import kotlin.time.Instant
import kotlinx.coroutines.flow.first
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
 * Settings → Mood → Goals against an in-memory database and a fixed clock (Wed Oct 14 2026, 9:41 PM in Los Angeles):
 * + GOAL puts a goal on Today's line and its ON TODAY switch takes it off again, and ending a goal then starting it
 * again keeps the old goal's history.
 */
@RunWith(AndroidJUnit4::class)
class GoalsSettingsTest {
    @get:Rule
    val compose = createComposeRule()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private lateinit var database: MyFastingAppDatabase
    private lateinit var repository: MoodRepository
    private lateinit var settings: MoodSettings
    private lateinit var viewModel: MoodViewModel
    private lateinit var storeFile: File
    private val zone = TimeZone.of("America/Los_Angeles")
    private val nowMillis = Instant.parse("2026-10-15T04:41:00Z").toEpochMilliseconds()
    private val today = LocalDate(2026, 10, 14)
    private val reading = hashedUid("activity", "reading")

    @Before
    fun setUp() {
        database = Room.inMemoryDatabaseBuilder(context, MyFastingAppDatabase::class.java).build()
        val clock = object : Clock {
            override fun now() = Instant.fromEpochMilliseconds(nowMillis)
        }
        repository = MoodRepository(database.moodDao(), { block -> database.withTransaction { block() } }, clock, { zone })
        storeFile = File(context.cacheDir, "goals-settings-test-${System.nanoTime()}.preferences_pb")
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

    private fun show() {
        compose.setContent {
            val state by viewModel.state.collectAsState()
            state?.let { GoalsScreen(it, viewModel, onBack = {}) }
        }
        compose.waitUntil(5_000) { viewModel.state.value?.loaded == true }
        compose.waitForIdle()
    }

    private fun goals(): List<Goal> = runBlocking { database.moodDao().allGoals() }

    private fun waitFor(tag: String) = compose.waitUntil(5_000) { compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty() }

    private fun waitForText(text: String) = compose.waitUntil(5_000) { compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty() }

    @Test
    fun anAddedGoalShowsOnTodayUntilItsSwitchIsTurnedOff() {
        show()
        compose.onNodeWithTag("add-goal").performClick()
        waitFor("cell-$reading")
        compose.onNodeWithTag("cell-$reading").performClick() // step 1: the entry sheet's grid
        waitFor("goal-save")
        compose.onNodeWithText("Times a week").performClick()
        compose.onNodeWithContentDescription("Fewer days a week").performClick() // 3 → 2
        compose.onNodeWithTag("goal-met-line").assert(hasText("A week is met when 2 of its days, Monday to Sunday, have reading. It starts counting today."))
        compose.onNodeWithText("The first goal there").assertExists() // no goal on Today yet
        compose.onNodeWithTag("goal-save").performClick()

        compose.waitUntil(5_000) { goals().size == 1 }
        val goal = goals().single()
        assertEquals(listOf(reading, Goal.WEEKLY, 2, today.toString()), listOf(goal.activityUid, goal.repeat, goal.times, goal.startDate))
        // Today's line is MoodState.goalLine: the new goal is on it.
        compose.waitUntil(5_000) { viewModel.state.value?.goalLine?.goals?.map { it.goal.uid } == listOf(goal.uid) }
        waitFor("on-today-${goal.uid}")
        compose.onNodeWithTag("on-today-${goal.uid}").assertIsOn()
        val row = compose.onNodeWithTag("goal-${goal.uid}").fetchSemanticsNode().boundsInRoot

        compose.onNodeWithTag("on-today-${goal.uid}").performClick()
        compose.waitUntil(5_000) { viewModel.state.value?.goalLine == null }
        assertEquals(setOf(goal.uid), runBlocking { settings.prefs.first().hiddenGoals })
        assertTrue(viewModel.state.value!!.todayGoals.isEmpty())
        compose.onNodeWithTag("on-today-${goal.uid}").assertIsOff()
        assertEquals(row, compose.onNodeWithTag("goal-${goal.uid}").fetchSemanticsNode().boundsInRoot) // the switch moves nothing
        // Still an active goal: only Today's line lost it.
        assertEquals(listOf(goal.uid), viewModel.state.value!!.activeGoals.map { it.uid })
    }

    @Test
    fun endingAGoalAndStartingItAgainKeepsItsHistory() {
        val old = Goal(uid = "g-read", activityUid = reading, repeat = Goal.WEEKLY, times = 2, startDate = "2026-09-21", updatedEpochMillis = 1)
        runBlocking {
            database.moodDao().upsertGoals(listOf(old))
            // Weeks of Sep 21 and Oct 5 met, Sep 28 missed, this week 1 of 2 so far: 6 days in all.
            listOf("2026-09-22", "2026-09-24", "2026-09-29", "2026-10-06", "2026-10-08", "2026-10-13").forEach { day ->
                repository.saveEntry(MoodEntry(uid = "", date = day, minuteOfDay = 20 * 60, moodUid = "mood-4", activityUids = setOf(reading)))
            }
        }
        show()
        waitFor("goal-g-read")
        compose.onNodeWithTag("goal-g-read").performClick()
        waitForText("End goal")
        compose.onNode(hasText("DAYS")).assert(hasText("6"))
        compose.onNode(hasText("MET")).assert(hasText("2 of 3"))

        // Undo, where End goal was, puts it back as it was.
        compose.onNodeWithText("End goal").performClick()
        compose.waitUntil(5_000) { goals().single().isEnded(today) }
        waitForText("Undo")
        compose.onNodeWithText("Undo").performClick()
        compose.waitUntil(5_000) { !goals().single().isEnded(today) }
        assertEquals(old, goals().single().copy(updatedEpochMillis = old.updatedEpochMillis))
        waitForText("End goal")

        compose.onNodeWithText("End goal").performClick()
        compose.waitUntil(5_000) { goals().single().isEnded(today) }
        waitForText("Start again") // the same sheet, now the ended goal's
        compose.onNode(hasText("DAYS")).assert(hasText("6"))
        // This week, cut short at 1 of 2, isn't a miss: still 2 of 3.
        compose.onNode(hasText("MET")).assert(hasText("2 of 3"))
        val ended = goals().single()
        assertEquals(listOf("2026-09-21", "2026-10-13", true), listOf(ended.startDate, ended.endDate, ended.archived))

        compose.onNodeWithText("Start again").performClick()
        compose.waitUntil(5_000) { goals().size == 2 }
        val again = goals().single { it.uid != "g-read" }
        assertEquals(listOf(reading, Goal.WEEKLY, 2, today.toString(), null, false), listOf(again.activityUid, again.repeat, again.times, again.startDate, again.endDate, again.archived))
        assertEquals(ended, goals().single { it.uid == "g-read" }) // the old one as it was
        compose.waitUntil(5_000) { viewModel.state.value?.goals?.size == 2 }
        val state = viewModel.state.value!!
        assertEquals(6, state.goalStats(ended).days)
        assertEquals(listOf(again.uid), state.activeGoals.map { it.uid })
        assertEquals(listOf("g-read"), state.endedGoals.map { it.uid })
        waitFor("goal-${again.uid}")
        compose.onNodeWithTag("ended-row").performClick()
        waitFor("goal-g-read")
    }
}
