package io.abbasi.daybook.mood.ui

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.abbasi.daybook.mood.LEVEL_NAMES
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodViewModel
import java.time.LocalDate
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.BeforeClass
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.ui.MyFastingApp
import org.myfastingapp.app.ui.MyFastingAppViewModel

/**
 * The owner-only gate as the app applies it (MOOD_SPEC decision 4), with mood switched on and entries today and the
 * day before yesterday: a release install under a family login shows no MOOD tab, no Mood card, nothing about mood on
 * Today or in Log; the owner's release install shows mood without the privacy line. Runs on the .dev app's own data
 * and puts it back.
 */
@RunWith(AndroidJUnit4::class)
class MoodGateTest {
    @get:Rule
    val compose = createComposeRule()

    private val app get() = ApplicationProvider.getApplicationContext<MyFastingAppApplication>()
    private val container get() = app.container
    private var wasOn = false
    private var had = emptySet<String>()

    @Before
    fun moodOnWithEntries() = runBlocking {
        wasOn = container.moodSettings.prefs.first().enabled
        had = container.moodRepository.entries.first().map { it.uid }.toSet()
        container.moodSettings.setEnabled(true)
        container.moodRepository.ensureDefaultMoods()
        val today = LocalDate.now()
        listOf(today, today.minusDays(2)).forEach { day ->
            container.moodRepository.saveEntry(MoodEntry(uid = "", date = day.toString(), minuteOfDay = 0, moodUid = "mood-4"))
        }
    }

    @After
    fun putItBack() = runBlocking {
        container.moodRepository.entries.first().filter { it.uid !in had }.forEach { container.moodRepository.deleteEntry(it.uid) }
        container.moodSettings.setEnabled(wasOn)
    }

    private fun showApp(isDevBuild: Boolean, login: String) {
        compose.setContent {
            val viewModel: MyFastingAppViewModel = viewModel(
                factory = MyFastingAppViewModel.factory(
                    application = app,
                    repository = container.repository,
                    settingsStore = container.settingsStore,
                    reminderScheduler = container.reminderScheduler,
                    homeBackup = container.homeBackup,
                ),
            )
            val moodViewModel: MoodViewModel = viewModel { MoodViewModel(container.moodRepository, container.moodSettings) }
            MyFastingApp(viewModel, moodViewModel, isDevBuild = isDevBuild, backupLogin = flowOf(login), ownerLogin = "owner@example.test")
        }
        compose.waitUntil(5_000) { compose.onAllNodesWithText("TODAY").fetchSemanticsNodes().isNotEmpty() }
        compose.waitForIdle()
    }

    /** Log's week label shows "good" with mood on. */
    private val weekMood = SemanticsMatcher("a week's mood") { node ->
        node.config.getOrNull(SemanticsProperties.Text).orEmpty().any { t -> t.text in LEVEL_NAMES.values }
    }

    @Test
    fun aFamilyReleaseInstallShowsNoMoodAnywhere() {
        showApp(isDevBuild = false, login = "family@example.com")
        compose.onAllNodesWithText("MOOD").assertCountEquals(0)
        compose.onAllNodes(hasContentDescription("mood", substring = true, ignoreCase = true)).assertCountEquals(0)
        compose.onAllNodes(hasText("YESTERDAY IS STILL OPEN", substring = true)).assertCountEquals(0)

        compose.onNodeWithText("LOG").performClick()
        compose.waitForIdle()
        compose.onAllNodes(weekMood).assertCountEquals(0)

        compose.onNodeWithText("TODAY").performClick()
        compose.onNodeWithContentDescription("Settings").performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("FASTING SCHEDULE").fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodes(hasText("Adds a Mood tab", substring = true)).assertCountEquals(0)
        compose.onAllNodesWithText(MOOD_PRIVACY_LINE).assertCountEquals(0)
    }

    @Test
    fun theOwnersReleaseInstallShowsMoodWithoutThePrivacyLine() {
        showApp(isDevBuild = false, login = "owner@example.test")
        compose.onNodeWithText("MOOD").assertExists()
        assertTrue(compose.onAllNodes(hasContentDescription("mood good", substring = true)).fetchSemanticsNodes().isNotEmpty())

        compose.onNodeWithContentDescription("Settings").performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("FASTING SCHEDULE").fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasText("Adds a Mood tab", substring = true)).assertExists()
        compose.onAllNodesWithText(MOOD_PRIVACY_LINE).assertCountEquals(0)
    }

    companion object {
        // The app's real database and settings, so only ever on "Daybook dev".
        @BeforeClass
        @JvmStatic
        fun onlyOnTheDevApp() {
            val packageName = ApplicationProvider.getApplicationContext<android.content.Context>().packageName
            check(packageName.endsWith(".dev")) { "Refusing to run against $packageName: it uses the app's real data." }
        }
    }
}
