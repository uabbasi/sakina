package org.myfastingapp.app

import java.time.Instant
import java.time.ZoneId
import org.junit.Assert.*
import org.junit.Test
import org.myfastingapp.app.data.privateMacOrigin
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.ui.MyFastingAppUiState
import org.myfastingapp.app.ui.fastBrief

class SakinaPlannerTest {
    @Test fun onlyMacPrivateOrigins() {
        assertEquals("https://desk.example.ts.net:47833", privateMacOrigin(" https://Desk.Example.ts.net:47833/ "))
        assertEquals("https://desk.example.ts.net", privateMacOrigin("https://desk.example.ts.net:443"))
        listOf("http://desk.example.ts.net", "https://desk.example.ts.net.example.org", "https://ts.net",
            "https://user@desk.example.ts.net", "https://desk.example.ts.net:65536", "https://desk.example.ts.net:0",
            "https://desk.example.ts.net:", "https://desk.example.ts.net/pair", "https://desk.example.ts.net/?code=1",
            "https://desk.example.ts.net/#token", "https://-bad.example.ts.net").forEach { assertNull(it, privateMacOrigin(it)) }
    }

    @Test fun briefReadsCurrentFastThenScheduledDay() {
        val zone = ZoneId.of("UTC")
        val now = Instant.parse("2026-02-02T09:00:00Z").toEpochMilli()
        val state = MyFastingAppUiState(settings = UserSettings(schedule = FastingSchedule(isSet = true)))
        val active = FastSession(1, "custom", "Custom", 3600, now, null, now, now)
        assertTrue(fastBrief(state.copy(activeSession = active), now, zone).contains("10:00"))
        assertTrue(fastBrief(state, now, zone).contains("8:00"))
        assertTrue(fastBrief(MyFastingAppUiState(), now, zone).contains("No fast"))
    }
}
