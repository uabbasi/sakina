package org.myfastingapp.app

import android.Manifest
import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.provider.MediaStore
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.test.rule.GrantPermissionRule
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.myfastingapp.app.data.*

class SakinaSourceImportTest {
    @get:Rule(order = 0) val permissions = GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)
    @get:Rule(order = 1) val screen = createAndroidComposeRule<MainActivity>()

    @Test fun reviewDoesNotWriteAndAcceptedSourcesSurviveReopening(): Unit = runBlocking {
        val app = ApplicationProvider.getApplicationContext<Context>()
        check(app.packageName.endsWith(".dev"))
        val store = PhoneSources(app)
        val files = mutableListOf<Uri>()
        fun pick(name: String, mime: String, text: String): Uri {
            val uri = checkNotNull(app.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, name)
                put(MediaStore.MediaColumns.MIME_TYPE, mime)
            }))
            files.add(uri)
            app.contentResolver.openOutputStream(uri)!!.bufferedWriter().use { it.write(text) }
            return uri
        }
        try {
            val note = store.review(pick("Planning-${System.nanoTime()}.md", "text/markdown", "# Plan\nReview the design on Friday."), ImportKind.Markdown)
            assertFalse(store.notes.first().any { it.source == note.source })
            store.import(note)
            val copy = PhoneSources(app)
            assertTrue(findPassages(copy.notes.first(), "When is the design review?").any { it.title == note.name && it.line == 2 })
            val finance = copy.review(pick("Expenses.csv", "text/csv", "Date,Description,Amount\n2026-01-01,Demo,-9.50"), ImportKind.Transactions)
            val previous = copy.transactions.first()
            assertEquals(previous, PhoneSources(app).transactions.first())
            copy.import(finance)
            assertEquals("-9.50", PhoneSources(app).transactions.first().single().dollars)
            screen.waitUntil(10_000) { screen.onAllNodesWithText("SAKINA").fetchSemanticsNodes().isNotEmpty() }
            screen.onNodeWithText("SAKINA").performClick()
            screen.onNodeWithText("Notes").performClick()
            screen.onNode(hasSetTextAction()).performTextInput("design review")
            screen.onNodeWithText("Ask my notes", ignoreCase = true).performClick()
            screen.waitUntil(5_000) { screen.onAllNodesWithText(note.name + " · line 2").fetchSemanticsNodes().isNotEmpty() }
            screen.onAllNodesWithText("Ask on this phone").onFirst().performClick()
            screen.waitUntil(45_000) {
                listOf("A local model isn’t ready", "Local AI is unavailable", "Gemini Nano · On this phone").any {
                    screen.onAllNodesWithText(it, substring = true).fetchSemanticsNodes().isNotEmpty()
                }
            }
            screen.onNodeWithText("Finance").performClick()
            screen.onNodeWithText("2026-01 · Spent $9.50", substring = true).assertExists()
        } finally {
            files.forEach { app.contentResolver.delete(it, null, null) }
        }
    }
}
