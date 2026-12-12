package org.myfastingapp.app

import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue
import org.junit.Test
import org.myfastingapp.app.data.*

class PhoneSourcesTest {
    @Test fun extractsVerbatimPassagesWithSourceAndLine() {
        val note = PhoneNote("document-1", "Workshop.md", "# Agenda\nDelivery is Thursday.\nMeet in room four.")
        val passages = findPassages(listOf(note), "When is delivery?")
        assertEquals(listOf(Passage("Workshop.md", 2, "Delivery is Thursday.")), passages)
        assertTrue(findPassages(listOf(note), "Where is the invoice?").isEmpty())
    }

    @Test fun spendingMatchesMacRefundAndTransferRules() {
        val rows = readLedger("Date,Payee,Amount,Type,Currency\r\n2/2/2026,\"Market, North\",($48.75),expense,USD\r\n2026-02-03,Refund,3.75,expense,USD\n2026-02-03,Pay,100,income,USD\n2026-02-03,Transfer,-50,transfer,USD", ImportKind.Transactions)
        assertEquals("Market, North", rows.first().name)
        assertEquals(0, rows.sumOf { it.income }.compareTo("100".toBigDecimal()))
        assertEquals(0, rows.sumOf { it.expense }.compareTo("45.00".toBigDecimal()))
    }

    @Test fun balancesUseLatestEachAccountAndRespectSignedBalance() {
        val csv = "Date,Account,Balance,Class,Account ID\n2026-02-01,Cash,100,Asset,a\n2026-02-03,Cash,175,Asset,a\n2026-02-01,Card,25,Liability,b"
        val records = readLedger(csv, ImportKind.Balances)
        val current = latestBalances(records)
        assertEquals(2, current.size)
        assertEquals(0, current.sumOf { it.amount }.compareTo("150".toBigDecimal()))
        val signed = readLedger(csv.replace("Account,Balance", "Account,Signed Balance"), ImportKind.Balances)
        assertEquals("25", signed.last().dollars)
    }

    @Test fun malformedImportsAreRejectedAsAWhole() {
        for (row in listOf("2/30/2026,Example,1,USD", "2/2/2026,Example,1,EUR", "2/2/2026,\"Missing quote,1,USD", "2/2/2026,Example,0.001,USD"))
            assertFailsWith<IllegalArgumentException> { readLedger("Date,Description,Amount,Currency\n$row", ImportKind.Transactions) }
        assertFailsWith<IllegalArgumentException> {
            readLedger("Date,Account,Balance\n2026-01-01,Checking,2\n2026-01-01,Checking,3", ImportKind.Balances)
        }
    }
}
