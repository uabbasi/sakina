package org.myfastingapp.app

import kotlin.test.assertEquals
import kotlin.test.assertTrue
import org.junit.Test
import org.myfastingapp.app.data.ImportKind
import org.myfastingapp.app.data.LedgerRow
import org.myfastingapp.app.data.csvRows
import org.myfastingapp.app.data.readLedger
import org.myfastingapp.app.ui.balanceTimeline
import org.myfastingapp.app.ui.categorySpending
import org.myfastingapp.app.ui.financeLedgerCsv
import org.myfastingapp.app.ui.ledgerSelection

class AndroidFinanceLedgerTest {
    private val transactions = listOf(
        LedgerRow("2026-06-02", "Grocery, \"East\"", "-25.73", "Expense", "Food", "Checking"),
        LedgerRow("2026-06-03", "Refund", "5.13", "Expense", "Food", "Checking"),
        LedgerRow("2026-06-04", "Savings move", "-70", "Transfer", "Savings", "Checking"),
        LedgerRow("2026-06-01", "Bus", "-3", account = "Travel"),
        LedgerRow("2026-05-10", "Older grocery", "-25", "Expense", "Food", "Joint"),
    )

    @Test fun shoppingCategoryNetsRefundsAndLedgerSearchUsesMonthCategoryAndAccount() {
        val june = transactions.filter { it.date.startsWith("2026-06") }
        assertEquals(listOf("Food" to "20.60".toBigDecimal(), "Uncategorized" to "3".toBigDecimal()), categorySpending(june))
        assertEquals(listOf("Refund", "Grocery, \"East\""), ledgerSelection(june, "Food", " CHECKING ").map { it.name })
        assertEquals("Bus", ledgerSelection(june, null, "uncategorized").single().name)
        assertEquals("Savings move", ledgerSelection(june, null, "savings").single().name)
        assertTrue(ledgerSelection(june, "Food", "travel").isEmpty())
    }

    @Test fun balanceDatesCarryForwardAccountsAndMoveAHoldingAcrossZero() {
        val rows = listOf(
            LedgerRow("2026-06-04", "Renamed", "70", account = "a"),
            LedgerRow("2026-06-02", "Overdrawn", "-50", account = "a"),
            LedgerRow("2026-06-03", "Cash", "100", account = "b"),
        )
        val days = balanceTimeline(rows)
        assertEquals(listOf("-50", "50", "170"), days.map { it.net.toPlainString() })
        assertEquals(listOf("0", "100", "170"), days.map { it.assets.toPlainString() })
        assertEquals(listOf("50", "50", "0"), days.map { it.debts.toPlainString() })
    }

    @Test fun exportedSelectionAndFullSignedBalanceHistoryCanBeImportedAgain() {
        val selected = ledgerSelection(transactions, "Food", "checking")
        assertEquals(selected, readLedger(financeLedgerCsv(ImportKind.Transactions, selected), ImportKind.Transactions))
        val balances = readLedger("Date,Account,Balance,Class,Account ID\n2026-06-02,Card,10,Liability,b\n2026-06-04,Card,20,Liability,b", ImportKind.Balances)
        assertEquals(balances, readLedger(financeLedgerCsv(ImportKind.Balances, balances), ImportKind.Balances))
        val unusual = LedgerRow("2026-06-05", "=example", "-2")
        val fields = csvRows(financeLedgerCsv(ImportKind.Transactions, listOf(unusual))).last()
        assertEquals("'=example", fields[1])
        assertEquals("-2", fields[2])
    }
}
