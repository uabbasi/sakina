package org.myfastingapp.app

import kotlin.test.assertEquals
import kotlin.test.assertTrue
import org.junit.Test
import org.myfastingapp.app.data.*

class PhonePassageSearchTest {
    @Test fun misspelledJapaneseQuestionNeedsBothSubjectsAndReturnsTheRealNoteBody() {
        val query = "what is japanse techniques that are cool"
        val distractors = listOf(
            PhoneNote("fictional:quotes", "Final Quotes.md", "It is cool that we learn from one another."),
            PhoneNote("fictional:summer", "Longevity.md", "These techniques are cool in summer."),
        )
        assertTrue(findPassages(distractors, query).isEmpty())
        val proof = "Prune the shoots every two years to grow straight timber."
        val note = PhoneNote("fictional:forestry", "Articles/Ancient Japanese Technique.md",
            "---\ntitle: Ancient Japanese Technique\n---\n## Highlights\n> ![](image.png)\n> $proof ([View Highlight](https://example.test/highlight))")
        assertEquals(listOf(Passage(note.title, 6, proof)), findPassages(distractors + note, query))
        val search = PhonePassageSearch(query)
        assertTrue(search.titlePriority(note.title) > search.titlePriority("Techniques.md"))
        assertTrue(findPassages(listOf(note.copy(body = "---\ntitle: techniques\n---\n# Japanese techniques\n<!-- Hidden content -->")), query).isEmpty())
    }

    @Test fun strongerLateSourcesReplaceFirstFiveAndExactBeatsSimilarTitle() {
        val notes = (1..8).map { PhoneNote("fictional:$it", "Smelling $it.md", "Scent develops during harvest.") }
        val fact = "Smelting separates metal from ore."
        val late = PhoneNote("fictional:foundry", "Zinc foundry.md", fact)
        assertEquals(Passage(late.title, 1, fact), findPassages(notes + late, "What is smelting?").first())
        assertEquals(5, findPassages(notes + late, "What is smelting?").size)
    }

    @Test fun pluralAndTransposedWordsCanMatchAcrossHeadingAndBody() {
        val note = PhoneNote("fictional:school", "Practice.md", "# Ancient technique\nKnot the ropes before stretching.")
        assertEquals(Passage(note.title, 2, "Knot the ropes before stretching."), findPassages(listOf(note), "technqiue rope").single())
        assertTrue(findPassages(listOf(note), "rope telescope").isEmpty())
    }
}
