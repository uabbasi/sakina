package org.myfastingapp.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import io.abbasi.daybook.ui.StillBody
import io.abbasi.daybook.ui.StillButton
import io.abbasi.daybook.ui.StillButtonKind
import java.math.BigDecimal
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.ImportKind
import org.myfastingapp.app.data.LedgerRow
import org.myfastingapp.app.data.latestBalances
import org.myfastingapp.app.data.usd

private val LedgerRow.categoryLabel get() = category.ifBlank { "Uncategorized" }

internal fun ledgerSelection(rows: List<LedgerRow>, category: String?, search: String): List<LedgerRow> =
    rows.filter { row ->
        (category == null || row.categoryLabel == category) &&
            listOf(row.name, row.account, row.categoryLabel).any { it.contains(search.trim(), ignoreCase = true) }
    }.sortedByDescending { it.date }

internal fun categorySpending(rows: List<LedgerRow>): List<Pair<String, BigDecimal>> =
    rows.filter { it.expense.signum() != 0 }.groupBy { it.categoryLabel }
        .map { (name, entries) -> name to entries.sumOf { it.expense } }
        .sortedWith(compareByDescending<Pair<String, BigDecimal>> { it.second }.thenBy { it.first })

internal data class BalancePoint(val date: String, val assets: BigDecimal, val debts: BigDecimal) {
    val net get() = assets - debts
}

internal fun balanceTimeline(rows: List<LedgerRow>): List<BalancePoint> {
    var assets = BigDecimal.ZERO
    var debts = BigDecimal.ZERO
    val latest = mutableMapOf<String, BigDecimal>()
    return rows.groupBy { it.date }.toSortedMap().map { (date, accounts) ->
        for (row in accounts) {
            val value = row.amount
            val previous = latest.put(row.account, value) ?: BigDecimal.ZERO
            assets += value.max(BigDecimal.ZERO) - previous.max(BigDecimal.ZERO)
            debts += previous.min(BigDecimal.ZERO) - value.min(BigDecimal.ZERO)
        }
        BalancePoint(date, assets, debts)
    }
}

internal fun financeLedgerCsv(kind: ImportKind, rows: List<LedgerRow>): String {
    fun cell(text: String): String {
        val prefix = if (text.firstOrNull() in listOf('=', '+', '-', '@', '\t', '\n', '\r')) "'" else ""
        return "\"" + prefix + text.replace("\"", "\"\"") + "\""
    }
    val transactions = kind == ImportKind.Transactions
    require(transactions || kind == ImportKind.Balances)
    return buildString {
        append(if (transactions) "Date,Description,Amount,Category,Account,Type\r\n" else "Date,Account,Signed Balance,Class,Account ID\r\n")
        for (row in rows) {
            val fields = if (transactions) listOf(cell(row.date), cell(row.name), row.amount.toPlainString(),
                cell(row.category), cell(row.account), cell(row.type))
            else listOf(cell(row.date), cell(row.name), row.amount.toPlainString(), cell(row.type), cell(row.account))
            append(fields.joinToString(",")).append("\r\n")
        }
    }
}

@Composable
internal fun AndroidFinanceLedger(kind: ImportKind, rows: List<LedgerRow>) {
    val spending = kind == ImportKind.Transactions
    val title = if (spending) "Spending" else "Net worth"
    var open by rememberSaveable { mutableStateOf(false) }
    Text(title, style = valueStyle)
    if (rows.isEmpty()) {
        StillBody(if (spending) "Import a USD statement with Date, Description and Amount. Include Type for transfers or refunds."
            else "Import Date, Account and Balance. Use a negative balance or a Liability class for debt.")
        return
    }
    val summary = remember(kind, rows) {
        if (spending) {
            val month = rows.maxOf { it.date }.take(7)
            val period = rows.filter { it.date.startsWith(month) }
            month + " · Spent " + usd(period.sumOf { it.expense }) + " · Received " + usd(period.sumOf { it.income })
        } else usd(latestBalances(rows).sumOf { it.amount })
    }
    StillBody(summary)
    StillButton(if (spending) "Explore transaction ledger" else "Explore balance history", { open = true }, kind = StillButtonKind.Secondary)
    if (open) {
        Dialog(onDismissRequest = { open = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize(), color = Palette.Background) {
                Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 20.dp)) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text(title, style = MaterialTheme.typography.headlineLarge)
                        TextButton(onClick = { open = false }) { Text("Done") }
                    }
                    if (spending) SpendingLedger(rows) else BalanceHistory(rows)
                }
            }
        }
    }
}

@Composable
private fun SpendingLedger(rows: List<LedgerRow>) {
    val months = remember(rows) { rows.groupBy { it.date.take(7) }.toSortedMap(reverseOrder()) }
    var chosen by rememberSaveable { mutableStateOf("") }
    val month = chosen.takeIf { it == "All months" || it in months } ?: months.firstKey()
    val period = months[month] ?: rows
    var search by rememberSaveable { mutableStateOf("") }
    var category by rememberSaveable(month) { mutableStateOf<String?>(null) }
    var timeline by rememberSaveable { mutableStateOf(false) }
    val groups = remember(period) { categorySpending(period) }
    val active = category?.takeIf { name -> groups.any { it.first == name } }
    val filtered = remember(period, active, search) { ledgerSelection(period, active, search) }
    val income = remember(period) { period.sumOf { it.income } }
    val expense = remember(period) { period.sumOf { it.expense } }
    LazyColumn(contentPadding = PaddingValues(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item {
            TextButton(onClick = { timeline = !timeline }) { Text("Period · $month") }
            StillBody("Income " + usd(income) + " · Spending " + usd(expense) + " · After spending " + usd(income - expense))
        }
        if (timeline) {
            item { TextButton(onClick = { chosen = "All months"; timeline = false }) { Text("All months") } }
            items(months.keys.toList()) { label ->
                val values = months.getValue(label)
                val summary = remember(values) { "Spent " + usd(values.sumOf { it.expense }) + " · Received " + usd(values.sumOf { it.income }) }
                TextButton(onClick = { chosen = label; timeline = false }) { Text("$label · $summary") }
            }
        }
        if (groups.isNotEmpty()) {
            item { Text("Spending by category", style = valueStyle) }
            items(groups) { (label, amount) ->
                FilterChip(selected = active == label, onClick = { category = if (active == label) null else label },
                    label = { Text(label + " · " + usd(amount)) })
            }
        }
        item {
            Text("Transaction ledger", style = valueStyle)
            StillTextField(search, { search = it }, "Search description, account or category")
            if (active != null) TextButton(onClick = { category = null }) { Text("Show all categories") }
            StillBody("${filtered.size} transactions · USD")
            LedgerExport(ImportKind.Transactions, filtered)
        }
        items(filtered) { row ->
            Column {
                Text(row.name + " · " + usd(row.amount), style = valueStyle)
                StillBody(listOf(row.date, row.account, row.categoryLabel, row.type).filter(String::isNotBlank).joinToString(" · "))
            }
        }
    }
}

@Composable
private fun BalanceHistory(rows: List<LedgerRow>) {
    val history = remember(rows) { balanceTimeline(rows) }
    var chosen by rememberSaveable { mutableStateOf("") }
    var timeline by rememberSaveable { mutableStateOf(false) }
    val point = history.firstOrNull { it.date == chosen } ?: history.last()
    val accounts = remember(rows, point.date) { latestBalances(rows.filter { it.date <= point.date }) }
    LazyColumn(contentPadding = PaddingValues(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item {
            TextButton(onClick = { timeline = !timeline }) { Text("As of " + point.date) }
            Text(usd(point.net), style = MaterialTheme.typography.headlineMedium)
            StillBody("Assets " + usd(point.assets) + " · Liabilities " + usd(point.debts))
        }
        if (timeline) items(history.asReversed()) { day ->
            TextButton(onClick = { chosen = day.date; timeline = false }) { Text(day.date + " · " + usd(day.net)) }
        }
        item {
            Text("Accounts", style = valueStyle)
            StillBody("Each account uses its latest reported balance through " + point.date + ".")
        }
        items(accounts, key = { it.account }) { row ->
            Column {
                Text(row.name + " · " + usd(row.amount), style = valueStyle)
                StillBody(listOf(row.type, "Reported " + row.date).filter(String::isNotBlank).joinToString(" · "))
            }
        }
        item { LedgerExport(ImportKind.Balances, rows) }
    }
}

@Composable
private fun LedgerExport(kind: ImportKind, rows: List<LedgerRow>) {
    val resolver = LocalContext.current.contentResolver
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf("") }
    var writing by remember { mutableStateOf(false) }
    val create = rememberLauncherForActivityResult(CreateDocument("text/csv")) { uri ->
        if (uri != null) {
            writing = true
            val selection = rows
            scope.launch {
                try {
                    withContext(Dispatchers.IO) {
                        val content = financeLedgerCsv(kind, selection)
                        val stream = resolver.openOutputStream(uri, "wt") ?: error("Could not open destination")
                        stream.bufferedWriter(Charsets.UTF_8).use { it.write(content) }
                    }
                    status = "Exported ${selection.size} records."
                } catch (e: CancellationException) { throw e }
                catch (_: Exception) { status = "Couldn’t write the CSV. Choose a writable destination and try again." }
                finally { writing = false }
            }
        }
    }
    val transactions = kind == ImportKind.Transactions
    TextButton(enabled = rows.isNotEmpty() && !writing, onClick = {
        status = ""
        create.launch(if (transactions) "Sakina transactions.csv" else "Sakina balances.csv")
    }) { Text(if (transactions) "Export filtered transactions" else "Export balance history") }
    if (status.isNotEmpty()) StillBody(status)
}
