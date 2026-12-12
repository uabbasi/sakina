package org.myfastingapp.app

import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue
import org.junit.Test
import org.myfastingapp.app.data.PortfolioFile
import org.myfastingapp.app.data.PortfolioLedger
import org.myfastingapp.app.data.parsePortfolioCSV

class PortfolioLedgerTest {
    private val positions = "Date,Account,Symbol,Name,Market Value,Quantity,Cost Basis,Cumulative Net Flows,Currency"
    private val lots = "As Of,Account Name,Ticker,Date Acquired,Shares,Cost Basis Total"

    @Test fun holdingsRoundTripAppleColumnsAndExactDecimals() {
        val data = parsePortfolioCSV("$positions\n3/1/2026,Broker,EX,\"Example, Inc\",\"$1,234.55\",0.012345678901,1000,-12.10,USD", PortfolioFile.Holdings)
        val row = data.holdings.single()
        assertEquals("2026-03-01", row.date)
        assertEquals("1234.55", row.value)
        assertEquals("0.012345678901", row.quantity)
        assertEquals("-12.10", row.flows)
        assertEquals(data, parsePortfolioCSV(data.export(PortfolioFile.Holdings), PortfolioFile.Holdings))
    }

    @Test fun accountSnapshotsReplaceOnlyThatDateAndAccount() {
        val csv = "Date,Account,Symbol,Market Value"
        val initial = parsePortfolioCSV("$csv\n2026-01-01,A,X,2\n2026-02-01,A,X,3\n2026-02-01,B,X,4", PortfolioFile.Holdings)
        val file = parsePortfolioCSV("$csv\n2026-02-01,A,Y,5", PortfolioFile.Holdings)
        val updated = initial.merged(file)
        assertEquals(listOf("X", "X", "Y"), updated.holdings.map { it.symbol })
        assertEquals(listOf("2", "4", "5"), updated.holdings.map { it.value })
        assertEquals(updated, updated.merged(file))
    }

    @Test fun lotsReplaceMatchingSecurityAndRetainSiblingLots() {
        val initial = parsePortfolioCSV("$lots\n2026-02-01,A,X,2025-01-01,0.5,55\n2026-02-01,A,Y,2025-02-01,1,70", PortfolioFile.Lots)
        val imported = parsePortfolioCSV("$lots\n2026-02-01,A,X,2025-01-01,0.75,80\n2026-02-01,A,X,2025-01-01,0.1,11", PortfolioFile.Lots)
        val updated = initial.merged(imported)
        assertEquals(3, updated.lots.size)
        assertEquals(listOf("80", "11"), updated.lots.filter { it.symbol == "X" }.map { it.basis })
        assertEquals(updated.lots.toSet(), parsePortfolioCSV(updated.export(PortfolioFile.Lots), PortfolioFile.Lots).lots.toSet())
    }

    @Test fun requiresExplicitDateAndRejectsInvalidWholeFiles() {
        val nodate = "Ticker,Market Value\nEX,2.55"
        assertFailsWith<IllegalArgumentException> { parsePortfolioCSV(nodate, PortfolioFile.Holdings) }
        assertEquals("2026-01-01", parsePortfolioCSV(nodate, PortfolioFile.Holdings, "2026-01-01").holdings.single().date)
        for (row in listOf("2/31/2026,B,EX,Example,1,,,,USD", "2026-01-01,B,EX,Example,-1,,,,USD", "2026-01-01,B,EX,Example,1,,,,EUR", "2026-01-01,B,EX,Example,1,0.1234567890123,,,USD")) {
            assertFailsWith<IllegalArgumentException> { parsePortfolioCSV("$positions\n$row", PortfolioFile.Holdings) }
        }
        assertFailsWith<IllegalArgumentException> { parsePortfolioCSV("$lots\n2026-01-01,A,X,2026-02-01,1,5", PortfolioFile.Lots) }
        val duplicate = "2026-01-01,B,EX,Example,1,,,,USD"
        assertFailsWith<IllegalArgumentException> { parsePortfolioCSV("$positions\n$duplicate\n$duplicate", PortfolioFile.Holdings) }
    }

    @Test fun protectsSpreadsheetTextAndExportsNumericCells() {
        val book = parsePortfolioCSV("Date,Account,Ticker,Value\n2026-01-01,Bank,=EXAMPLE,15.20", PortfolioFile.Holdings)
        assertTrue(book.export(PortfolioFile.Holdings).contains("\"'=EXAMPLE\""))
        assertTrue(book.export(PortfolioFile.Holdings).contains(",15.20,"))
        assertTrue(PortfolioLedger().export(PortfolioFile.Lots).startsWith("Date,Account,Symbol,Date Acquired,Quantity,Cost Basis"))
    }
}
