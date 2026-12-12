package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.myfastingapp.app.backup.refusedWords
import org.myfastingapp.app.domain.UserArgumentError
import org.myfastingapp.app.domain.UserStateError
import org.myfastingapp.app.domain.userMessage

/** What reaches the screen after something fails: our own words, never a library's or a server's. */
class UserFacingTest {
    @Test
    fun ourOwnWordsShowAsTheyAre() {
        assertEquals("Start time cannot be in the future.", UserArgumentError("Start time cannot be in the future.").userMessage("Could not start fast."))
        assertEquals("Can't reach the home server.", UserStateError("Can't reach the home server.").userMessage("Could not back up."))
    }

    @Test
    fun everythingElseGetsThePlainLineForWhatWasBeingDone() {
        // A decode error names an internal field; an exception from a library or the database names its own.
        assertEquals("Could not end fast.", IllegalArgumentException("Session plan id is required.").userMessage("Could not end fast."))
        assertEquals("Could not end fast.", IllegalStateException("UNIQUE constraint failed: fast_sessions.id").userMessage("Could not end fast."))
        assertEquals("Could not end fast.", java.io.FileNotFoundException("open failed: ENOENT").userMessage("Could not end fast."))
        assertEquals("Could not end fast.", RuntimeException().userMessage("Could not end fast."))
    }

    @Test
    fun theyKeepTheTypeTheCodeAlreadyThrew() {
        assertTrue(UserArgumentError("x") is IllegalArgumentException)
        assertTrue(UserStateError("x") is IllegalStateException)
    }

    @Test
    fun aRefusedBackupIsToldInWordsNotAsAStatusCode() {
        assertEquals("this phone isn't allowed to back up.", refusedWords("403 forbidden"))
        assertEquals("the backup was too big for the server.", refusedWords("413 too_large"))
        assertEquals("the server couldn't use the backup.", refusedWords("400 bad_request"))
        assertEquals("the server had a problem.", refusedWords("0 "))
        assertEquals("the server had a problem.", refusedWords("500 boom"))
    }
}
