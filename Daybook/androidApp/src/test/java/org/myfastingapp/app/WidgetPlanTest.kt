package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.myfastingapp.app.widget.BarStyle
import org.myfastingapp.app.widget.HeightClass
import org.myfastingapp.app.widget.MoodStyle
import org.myfastingapp.app.widget.SIZE_CLASSES
import org.myfastingapp.app.widget.WidgetPlan
import org.myfastingapp.app.widget.WidthClass
import org.myfastingapp.app.widget.heightClass
import org.myfastingapp.app.widget.widgetPlan
import org.myfastingapp.app.widget.widthClass

class WidgetPlanTest {
    private fun combo(w: WidthClass, h: HeightClass, fasting: Boolean = true, mood: Boolean = true, logged: Boolean = false): WidgetPlan =
        widgetPlan(w, h, fasting = fasting, mood = mood, moodOnly = false, logged = logged)

    private fun moodOnly(w: WidthClass, h: HeightClass, logged: Boolean = false): WidgetPlan =
        widgetPlan(w, h, fasting = false, mood = true, moodOnly = true, logged = logged)

    @Test
    fun sizesFallIntoTheCellClassesALauncherOffers() {
        // 2, 3 and 4 cells wide are about 110, 180 and 250 dp; 1, 2 and 3-or-more tall about 40-70, 110 and 180-250.
        assertEquals(listOf(WidthClass.Narrow, WidthClass.Medium, WidthClass.Wide), listOf(110f, 180f, 250f).map(::widthClass))
        assertEquals(listOf(HeightClass.Line, HeightClass.Tile, HeightClass.Roomy, HeightClass.Full), listOf(50f, 110f, 180f, 250f).map(::heightClass))
        // One entry per class, each the smallest size of its own, so the launcher's best fit lands on the class meant.
        assertEquals(12, SIZE_CLASSES.size)
        for ((w, h) in SIZE_CLASSES) {
            assertEquals(WidthClass.entries.indexOf(widthClass(w)) * 4 + HeightClass.entries.indexOf(heightClass(h)), SIZE_CLASSES.indexOf(w to h))
        }
    }

    @Test
    fun aNarrowOneRowWidgetIsJustTheTimer() {
        val plan = combo(WidthClass.Narrow, HeightClass.Line)
        assertEquals(MoodStyle.None, plan.mood)
        assertFalse(plan.remainingBeside)
        assertFalse(plan.remainingBelow)
        assertEquals(BarStyle.None, plan.bar)
        assertFalse(plan.phaseLine)
    }

    @Test
    fun aWideOneRowWidgetSharesTheRowWithMoodButDropsWhatIsLeft() {
        val withMood = combo(WidthClass.Wide, HeightClass.Line)
        assertEquals(MoodStyle.Button, withMood.mood)
        assertFalse(withMood.remainingBeside)
        // The same row for a family phone has no mood, and so has room for what's left.
        val family = combo(WidthClass.Wide, HeightClass.Line, mood = false)
        assertEquals(MoodStyle.None, family.mood)
        assertTrue(family.remainingBeside)
    }

    @Test
    fun theFiveFacesNeedWidthElseOneButton() {
        assertEquals(MoodStyle.Button, combo(WidthClass.Narrow, HeightClass.Tile).mood)
        assertEquals(MoodStyle.FacesPlain, combo(WidthClass.Medium, HeightClass.Tile).mood)
        assertEquals(MoodStyle.FacesPlain, combo(WidthClass.Wide, HeightClass.Tile).mood)
        assertEquals(MoodStyle.FacesNamed, combo(WidthClass.Wide, HeightClass.Full).mood)
        assertEquals(MoodStyle.Button, combo(WidthClass.Narrow, HeightClass.Full).mood)
    }

    @Test
    fun aLoggedDayIsOneSummaryRowAtAnyWidthThatHasFaces() {
        assertEquals(MoodStyle.Summary, combo(WidthClass.Medium, HeightClass.Tile, logged = true).mood)
        assertEquals(MoodStyle.Summary, combo(WidthClass.Wide, HeightClass.Full, logged = true).mood)
        assertEquals(MoodStyle.Button, combo(WidthClass.Narrow, HeightClass.Tile, logged = true).mood)
    }

    @Test
    fun fullSizeTellsMoreOfTheFastAndALabelledBarOnlyWhenWide() {
        val wide = combo(WidthClass.Wide, HeightClass.Full)
        assertTrue(wide.status)
        assertTrue(wide.phaseLine)
        assertEquals(BarStyle.Boxes, wide.bar)
        assertTrue(wide.moodLabel)
        val narrow = combo(WidthClass.Narrow, HeightClass.Full)
        assertFalse(narrow.status)
        assertTrue(narrow.phaseLine)
        assertEquals(BarStyle.Thin, narrow.bar)
        assertTrue(narrow.remainingBelow)
    }

    @Test
    fun aRoomyWidgetHasThePhaseAndBoxesButNotTheStatusOrALabel() {
        val plan = combo(WidthClass.Wide, HeightClass.Roomy)
        assertTrue(plan.phaseLine)
        assertEquals(BarStyle.Boxes, plan.bar)
        assertFalse(plan.status)
        assertFalse(plan.moodLabel)
        assertEquals(MoodStyle.FacesPlain, plan.mood)
        assertTrue(combo(WidthClass.Wide, HeightClass.Roomy, fasting = false).idleTitle)
    }

    @Test
    fun aMediumTileSpendsItsHeightOnWhatIsLeftNotTheBar() {
        val plan = combo(WidthClass.Medium, HeightClass.Tile)
        assertTrue(plan.remainingBelow)
        assertEquals(BarStyle.None, plan.bar)
        assertEquals(MoodStyle.FacesPlain, plan.mood)
    }

    @Test
    fun theNarrowestTileKeepsTheTimerTheBarAndTheMoodButtonOnly() {
        val plan = combo(WidthClass.Narrow, HeightClass.Tile)
        assertFalse(plan.remainingBeside)
        assertFalse(plan.remainingBelow)
        assertEquals(BarStyle.Thin, plan.bar)
        assertEquals(MoodStyle.Button, plan.mood)
    }

    @Test
    fun idleKeepsSTARTInEverySizeAndTheNameOnlyWhenThereIsHeight() {
        for (w in WidthClass.entries) for (h in HeightClass.entries) {
            val plan = combo(w, h, fasting = false)
            assertEquals("$w $h", h == HeightClass.Full || h == HeightClass.Roomy, plan.idleTitle)
            assertEquals(BarStyle.None, plan.bar)
            assertFalse(plan.remainingBeside)
        }
    }

    @Test
    fun noMoodDataMeansNoMoodAtAnySize() {
        for (w in WidthClass.entries) for (h in HeightClass.entries) {
            assertEquals(MoodStyle.None, combo(w, h, mood = false).mood)
            assertFalse(combo(w, h, mood = false).moodLabel)
        }
    }

    @Test
    fun theMoodWidgetHasNoFastPart() {
        for (w in WidthClass.entries) for (h in HeightClass.entries) {
            val plan = moodOnly(w, h)
            assertFalse(plan.status || plan.remainingBeside || plan.remainingBelow || plan.phaseLine || plan.idleTitle)
            assertEquals(BarStyle.None, plan.bar)
            assertTrue("$w $h", plan.mood != MoodStyle.None)
        }
        assertEquals(MoodStyle.FacesPlain, moodOnly(WidthClass.Wide, HeightClass.Line).mood)
        assertEquals(MoodStyle.FacesNamed, moodOnly(WidthClass.Wide, HeightClass.Tile).mood)
        assertEquals(MoodStyle.Button, moodOnly(WidthClass.Narrow, HeightClass.Line).mood)
    }
}
