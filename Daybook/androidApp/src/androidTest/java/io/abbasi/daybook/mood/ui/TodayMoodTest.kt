package io.abbasi.daybook.mood.ui

import android.Manifest
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.MoodEntry
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.BeforeClass
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.myfastingapp.app.MainActivity
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.domain.FastPlans

/**
 * Today with mood on, in the real app (MOOD_SPEC §3.5): three taps from the week strip save an entry, and the week
 * row and the times row under it keep their bounds. It turns mood on in the installed .dev app's settings, then puts
 * the switch and the entries back.
 */
@RunWith(AndroidJUnit4::class)
class TodayMoodTest {
    private val compose = createAndroidComposeRule<MainActivity>()

    /** Posting notifications is allowed before MainActivity starts, so its permission prompt never covers Today. */
    @get:Rule
    val chain: RuleChain = RuleChain.outerRule(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)).around(compose)

    private val container get() = ApplicationProvider.getApplicationContext<MyFastingAppApplication>().container

    @Test
    fun threeTapsFromTodaysWeekStripAndNothingOnTodayMoves() {
        val wasOn = runBlocking { container.moodSettings.prefs.first().enabled }
        val had = runBlocking { container.moodRepository.entries.first().map { it.uid }.toSet() }
        val today = java.time.LocalDate.now()
        assumeTrue("today already has an entry", runBlocking { container.moodRepository.entries.first() }.none { it.date == today.toString() })
        runBlocking { container.moodSettings.setEnabled(true) }
        try {
            val weekday = today.dayOfWeek.name.lowercase().replaceFirstChar { it.uppercase() }
            val todayColumn = hasContentDescription("$weekday:", substring = true)
            compose.waitUntil(5_000) { compose.onAllNodes(todayColumn).fetchSemanticsNodes().isNotEmpty() }
            fun bounds(): List<Rect> = listOf(
                compose.onNode(todayColumn).fetchSemanticsNode().boundsInRoot,
                compose.onNodeWithText("STARTED").fetchSemanticsNode().boundsInRoot,
                compose.onNodeWithText("WEIGHT").fetchSemanticsNode().boundsInRoot,
            )
            val before = bounds()

            compose.onNode(todayColumn).performClick() // 1: the strip
            compose.waitUntil(5_000) { compose.onAllNodesWithText("How's your day?").fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithTag("face-4").performClick() // 2: a face
            compose.waitUntil(5_000) { compose.onAllNodesWithTag("save").fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithTag("save").performClick() // 3: SAVE
            compose.waitUntil(5_000) {
                runBlocking { container.moodRepository.entries.first() }.any { it.date == today.toString() && it.moodUid == "mood-4" }
            }
            compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("$weekday:", substring = true) and hasContentDescription("mood good", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            compose.waitForIdle()
            assertEquals(before, bounds())
        } finally {
            runBlocking {
                container.moodRepository.entries.first().filter { it.uid !in had }.forEach { container.moodRepository.deleteEntry(it.uid) }
                container.moodSettings.setEnabled(wasOn)
            }
        }
    }

    /**
     * The tightest Today (MOOD_SPEC §3.5): font scale 1.3, the schedule line keeping its space, and mood's squares with
     * the yesterday line's slot. Today doesn't scroll at all, so the rule closing STARTED, ENDS and WEIGHT is on screen:
     * not fasting (when the phone has no fast running) and with a fast running.
     */
    @Test
    fun todayFitsWithARunningFastAndTheScheduleLine() {
        val wasOn = runBlocking { container.moodSettings.prefs.first().enabled }
        val schedule = runBlocking { container.settingsStore.settings.first().schedule }
        val hadRunning = runBlocking { container.repository.allSessionsSnapshot().any { it.endEpochMillis == null } }
        runBlocking {
            container.moodSettings.setEnabled(true)
            container.settingsStore.setSchedule(schedule.copy(isSet = false))
        }
        val scrolls = LinkedHashMap<String, Float>()
        fun assertNoScroll(state: String) {
            Thread.sleep(1_000) // the schedule line's fold-out and the squares settle
            compose.waitForIdle()
            val started = compose.onNode(hasText("STARTED")).fetchSemanticsNode().boundsInRoot
            val today = compose.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.VerticalScrollAxisRange))
                .fetchSemanticsNodes().single { it.boundsInRoot.contains(started.topCenter) }
            val range = today.config[SemanticsProperties.VerticalScrollAxisRange]
            val density = compose.activity.resources.displayMetrics.density
            println("Today, $state: scrolls ${range.maxValue() / density} dp")
            scrolls[state] = range.maxValue() / density
        }
        try {
            compose.waitUntil(5_000) { runBlocking { !container.settingsStore.settings.first().schedule.isSet } }
            if (!hadRunning) {
                // Mood's squares are up once the week's days are described with their mood.
                compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("mood", substring = true)).fetchSemanticsNodes().isNotEmpty() }
                assertNoScroll("not fasting, with the schedule line")
                runBlocking { container.repository.startFast(FastPlans.builtIns.first()) }
            }
            // While a fast runs the schedule line is invisible and silent but keeps its space.
            compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("fasting now", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            assertNoScroll("a running fast")
            assertTrue("Today scrolls, in dp: $scrolls", scrolls.values.all { it == 0f })
        } finally {
            runBlocking {
                if (!hadRunning) container.repository.allSessionsSnapshot().filter { it.endEpochMillis == null }.forEach { container.repository.deleteFast(it.id) }
                container.settingsStore.setSchedule(schedule)
                container.moodSettings.setEnabled(wasOn)
            }
        }
    }

    /**
     * Today's goals line (MOOD_SPEC §3.9) at font scale 1.3: Today doesn't scroll without goals or with them, not fasting
     * or fasting, with the schedule line or a saved schedule. Then an entry with a goal's activity fills its disc and
     * changes the count while nothing else moves, and the line opens its sheet. The phone's own goals are kept off
     * Today meanwhile, and its running fast (if any) is taken out so every state is measured; its settings, schedule,
     * fasts and entries are put back.
     */
    @Test
    fun goalsLineFitsInEveryStateAndFillsWithoutMovingAnything() {
        val prefs = runBlocking { container.moodSettings.prefs.first() }
        val schedule = runBlocking { container.settingsStore.settings.first().schedule }
        val fastDao = container.database.fastSessionDao()
        val running = runBlocking { fastDao.getActive() }
        val had = runBlocking { container.moodRepository.entries.first().map { it.uid }.toSet() }
        val dao = container.database.moodDao()
        val group = ActivityGroup(uid = "test-goals-group", name = "test goals", order = 99)
        // One with an icon, one drawn as a monogram.
        val activities = listOf(Activity("test-goal-a", "test goal a", group.uid, "steps", 0), Activity("test-goal-b", "test goal b", group.uid, "", 1))
        val goals = mutableListOf<String>()
        val scrolls = LinkedHashMap<String, Float>()
        val line = hasContentDescription("Goals:", substring = true)
        fun measure(state: String) {
            Thread.sleep(1_000) // the schedule line's fold-out and the squares settle
            compose.waitForIdle()
            val started = compose.onNode(hasText("STARTED")).fetchSemanticsNode().boundsInRoot
            val today = compose.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.VerticalScrollAxisRange))
                .fetchSemanticsNodes().single { it.boundsInRoot.contains(started.topCenter) }
            val range = today.config[SemanticsProperties.VerticalScrollAxisRange]
            val density = compose.activity.resources.displayMetrics.density
            println("Today, $state: scrolls ${range.maxValue() / density} dp")
            scrolls[state] = range.maxValue() / density
        }
        fun fourStates(goalsOn: Boolean) {
            val with = if (goalsOn) "goals" else "no goals"
            compose.waitUntil(5_000) { compose.onAllNodes(line).fetchSemanticsNodes().isNotEmpty() == goalsOn }
            runBlocking { container.settingsStore.setSchedule(schedule.copy(isSet = false)) }
            compose.waitUntil(5_000) { runBlocking { !container.settingsStore.settings.first().schedule.isSet } }
            compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("fasting now", substring = true)).fetchSemanticsNodes().isEmpty() }
            measure("$with, not fasting, with the schedule line")
            runBlocking { container.repository.startFast(FastPlans.builtIns.first()) }
            compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("fasting now", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            measure("$with, fasting, with the schedule line")
            runBlocking { container.settingsStore.setSchedule(schedule.copy(isSet = true)) }
            measure("$with, fasting, schedule saved")
            runBlocking { fastDao.getActive()?.let { fastDao.deleteById(it.id) } }
            compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("fasting now", substring = true)).fetchSemanticsNodes().isEmpty() }
            measure("$with, not fasting, schedule saved")
        }
        try {
            runBlocking {
                running?.let { fastDao.deleteById(it.id) }
                dao.upsertGroups(listOf(group))
                dao.upsertActivities(activities)
                container.moodSettings.replace(prefs.copy(enabled = true, hiddenGoals = dao.allGoals().mapTo(HashSet()) { it.uid }))
            }
            compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("mood", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            fourStates(goalsOn = false)
            runBlocking { activities.forEach { goals += container.moodRepository.addGoal(it.uid, Goal.DAILY).uid } }
            fourStates(goalsOn = true)
            assertEquals("every state measured: $scrolls", 8, scrolls.size)
            assertTrue("Today scrolls, in dp: $scrolls", scrolls.values.all { it == 0f })

            // Logging fills a disc and changes the count; nothing moves. TalkBack names each goal.
            compose.waitUntil(5_000) {
                compose.onAllNodes(hasContentDescription("Goals: 0 of 2 done today. test goal a, not yet, test goal b, not yet")).fetchSemanticsNodes().isNotEmpty()
            }
            val weekday = java.time.LocalDate.now().dayOfWeek.name.lowercase().replaceFirstChar { it.uppercase() }
            fun bounds(): List<Float> {
                val goalsLine = compose.onNode(line).fetchSemanticsNode().boundsInRoot
                return listOf(goalsLine.left, goalsLine.top, goalsLine.bottom) + listOf(
                    compose.onNode(hasContentDescription("$weekday:", substring = true)).fetchSemanticsNode().boundsInRoot,
                    compose.onNodeWithText("STARTED").fetchSemanticsNode().boundsInRoot,
                    compose.onNodeWithText("WEIGHT").fetchSemanticsNode().boundsInRoot,
                ).flatMap { listOf(it.left, it.top, it.right, it.bottom) }
            }
            val before = bounds()
            runBlocking {
                val now = container.moodRepository.now()
                container.moodRepository.saveEntry(
                    MoodEntry("", now.date.toString(), now.hour * 60 + now.minute, "mood-4", activityUids = setOf("test-goal-a")),
                )
            }
            compose.waitUntil(5_000) { compose.onAllNodes(hasContentDescription("Goals: 1 of 2 done today. test goal a, done", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            compose.waitForIdle()
            assertEquals(before, bounds())

            // The sheet: every goal on Today with this week's count.
            compose.onNode(line).performClick()
            compose.waitUntil(5_000) { compose.onAllNodesWithText("Counted from your mood entries.").fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithText("GOALS · ${weekday.uppercase()}").fetchSemanticsNode()
            compose.onNode(hasContentDescription("test goal a, done, 1 of ", substring = true)).fetchSemanticsNode()
            compose.onNode(hasContentDescription("test goal b, not yet, 0 of ", substring = true)).fetchSemanticsNode()
        } finally {
            runBlocking {
                goals.forEach { container.moodRepository.deleteGoal(it) }
                container.moodRepository.entries.first().filter { it.uid !in had }.forEach { container.moodRepository.deleteEntry(it.uid) }
                dao.deleteActivities(activities.map { it.uid })
                dao.deleteGroups(listOf(group.uid))
                fastDao.getActive()?.let { fastDao.deleteById(it.id) }
                running?.let { fastDao.insert(it) }
                container.settingsStore.setSchedule(schedule)
                container.moodSettings.replace(prefs)
            }
        }
    }

    companion object {
        // MainActivity opens the installed app's real database and settings, so only ever run on "Daybook dev".
        @BeforeClass
        @JvmStatic
        fun refuseToRunOnTheRealApp() {
            val packageName = ApplicationProvider.getApplicationContext<android.content.Context>().packageName
            check(packageName.endsWith(".dev")) { "Refusing to run against $packageName: it uses the app's real data." }
        }
    }
}
