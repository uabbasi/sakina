package org.myfastingapp.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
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
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.StillAction
import io.abbasi.daybook.ui.StillBody
import io.abbasi.daybook.ui.StillButton
import io.abbasi.daybook.ui.StillButtonKind
import io.abbasi.daybook.ui.StillDialog
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.myfastingapp.app.data.*

@Composable
internal fun AndroidPersonalPortfolio() {
    var open by rememberSaveable { mutableStateOf(false) }
    StillButton("My holdings and tax lots", { open = true }, kind = StillButtonKind.Secondary)
    if (open) {
        Dialog(onDismissRequest = { open = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(modifier = Modifier.fillMaxSize(), color = Palette.Background) { PortfolioPage { open = false } }
        }
    }
}

@Composable
private fun PortfolioPage(close: () -> Unit) {
    val context = LocalContext.current
    val store = remember(context) { PortfolioStore(context) }
    val ledger by store.ledger.collectAsStateWithLifecycle(initialValue = PortfolioLedger())
    val scope = rememberCoroutineScope()
    var kind by rememberSaveable { mutableStateOf(PortfolioFile.Holdings) }
    var asOf by rememberSaveable { mutableStateOf("") }
    var selectedAccount by rememberSaveable { mutableStateOf("") }
    var selectedDate by rememberSaveable { mutableStateOf("") }
    var search by rememberSaveable { mutableStateOf("") }
    var sort by rememberSaveable { mutableStateOf("Market value") }
    var preview by remember { mutableStateOf<PortfolioLedger?>(null) }
    var inspected by remember { mutableStateOf<PortfolioPosition?>(null) }
    var showLots by rememberSaveable { mutableStateOf(false) }
    var showHistory by rememberSaveable { mutableStateOf(false) }
    var allocation by rememberSaveable { mutableStateOf(false) }
    var allocationGroup by rememberSaveable(selectedAccount, selectedDate) { mutableStateOf<String?>(null) }
    var allocationClass by rememberSaveable(selectedAccount, selectedDate, allocationGroup) { mutableStateOf<String?>(null) }
    var clearing by rememberSaveable { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf("") }

    fun run(operation: suspend () -> Unit) {
        if (busy) return
        busy = true
        status = ""
        scope.launch {
            try { operation() }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) { status = e.localizedMessage ?: "The portfolio could not be updated." }
            finally { busy = false }
        }
    }
    val pick = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) run { preview = store.review(uri, kind, asOf.trim()) }
    }
    val create = rememberLauncherForActivityResult(CreateDocument("text/csv")) { uri ->
        if (uri != null) run { store.export(uri, kind, ledger); status = "Exported ${kind.name.lowercase()}." }
    }

    val accounts = remember(ledger) { (ledger.holdings.map { it.account } + ledger.lots.map { it.account }).distinct().sorted() }
    val account = selectedAccount.takeIf { it in accounts } ?: accounts.firstOrNull().orEmpty()
    val holdings = remember(ledger, account) { ledger.holdings.filter { it.account == account } }
    val lots = remember(ledger, account) { ledger.lots.filter { it.account == account } }
    val dates = remember(holdings, lots) { (holdings.map { it.date } + lots.map { it.date }).distinct().sortedDescending() }
    val date = selectedDate.takeIf { it in dates } ?: dates.firstOrNull().orEmpty()
    val positions = remember(holdings, date) { holdings.filter { it.date == date } }
    val filtered = remember(positions, search, sort) {
        val rows = positions.filter { listOf(it.symbol, it.name, it.group, it.assetClass).any { label -> label.contains(search, ignoreCase = true) } }
        when (sort) {
            "Symbol" -> rows.sortedBy { it.symbol }
            "Asset class" -> rows.sortedWith(compareBy({ it.assetClass }, { it.symbol }))
            else -> rows.sortedByDescending { it.value.toBigDecimal() }
        }
    }

    LazyColumn(
        contentPadding = PaddingValues(20.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        modifier = Modifier.fillMaxSize().safeDrawingPadding(),
    ) {
        item {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text("My portfolio", style = MaterialTheme.typography.headlineLarge)
                TextButton(enabled = !busy, onClick = close) { Text("Done") }
            }
            if (status.isNotBlank()) StillBody(status)
            if (busy) LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        }
        item {
            StillTextField(asOf, { asOf = it }, "Date for undated holdings (YYYY-MM-DD)")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (file in PortfolioFile.entries) {
                    TextButton(enabled = !busy && preview == null, onClick = { kind = file; pick.launch(arrayOf("*/*")) }) {
                        Text("Import ${file.name.lowercase()}")
                    }
                }
            }
        }
        if (accounts.isEmpty()) {
            item { StillBody("Import holdings with Symbol or Name, Market Value, Date and Account. For open lots, include the acquisition date, shares and total cost basis.") }
        } else {
            item { PortfolioChoice("Account", account, accounts) { selectedAccount = it; selectedDate = "" } }
            item { PortfolioChoice("Statement date", date, dates) { selectedDate = it } }
            item {
                Text(usd(positions.sumOf { it.value.toBigDecimal() }), style = MaterialTheme.typography.headlineMedium)
                StillBody("${positions.size} holdings · $account · $date")
                TextButton(onClick = { showHistory = !showHistory }) { Text(if (showHistory) "Hide value history" else "Show value history") }
            }
            if (showHistory) {
                val byDate = holdings.groupBy { it.date }.toSortedMap(reverseOrder())
                items(byDate.keys.toList()) { day ->
                    StillBody(day + " · " + usd(byDate.getValue(day).sumOf { it.value.toBigDecimal() }))
                }
            }
            item {
                Row {
                    FilterChip(selected = !showLots, onClick = { showLots = false }, label = { Text("Holdings") })
                    Spacer(Modifier.width(8.dp))
                    FilterChip(selected = showLots, onClick = { showLots = true }, label = { Text("Open lots") })
                }
                StillTextField(search, { search = it }, if (showLots) "Filter by symbol" else "Filter by symbol, name, group or class")
                if (!showLots) PortfolioChoice("Sort", sort, listOf("Market value", "Symbol", "Asset class")) { sort = it }
            }
            if (!showLots && positions.isNotEmpty()) {
                item {
                    TextButton(onClick = { allocation = !allocation }) {
                        Text(if (allocation) "Hide allocation" else "Explore allocation")
                    }
                    if (allocation) {
                        val scoped = positions.filter {
                            (allocationGroup == null || it.group == allocationGroup) &&
                                (allocationClass == null || it.assetClass == allocationClass)
                        }
                        val total = scoped.sumOf { it.value.toBigDecimal() }
                        val byAllocation = scoped.groupBy {
                            when {
                                allocationGroup == null -> it.group
                                allocationClass == null -> it.assetClass
                                else -> it.symbol
                            }
                        }.mapValues { bucket -> bucket.value.sumOf { it.value.toBigDecimal() } }
                        if (allocationGroup != null) {
                            TextButton(onClick = {
                                if (allocationClass != null) allocationClass = null else allocationGroup = null
                            }) { Text("Back · " + listOfNotNull(allocationGroup, allocationClass).joinToString(" / ")) }
                        }
                        byAllocation.entries.sortedByDescending { it.value }.forEach { (label, amount) ->
                            val fraction = if (total.signum() > 0) amount.divide(total, java.math.MathContext.DECIMAL64).toFloat() else 0f
                            TextButton(onClick = {
                                when {
                                    allocationGroup == null -> allocationGroup = label
                                    allocationClass == null -> allocationClass = label
                                    else -> inspected = scoped.firstOrNull { it.symbol == label }
                                }
                            }) {
                                Column(Modifier.fillMaxWidth()) {
                                    Text(label + " · " + usd(amount) + " · " + java.text.NumberFormat.getPercentInstance().format(fraction))
                                    LinearProgressIndicator(progress = { fraction.coerceIn(0f, 1f) }, modifier = Modifier.fillMaxWidth())
                                }
                            }
                        }
                    }
                }
            }
            if (showLots) {
                val current = lots.filter { it.date == date && it.symbol.contains(search, ignoreCase = true) }.sortedWith(compareBy({ it.symbol }, { it.acquired }))
                if (current.isEmpty()) item { StillBody("No matching lots for this date.") }
                items(current) { lot ->
                    Column {
                        Text("${lot.symbol} · acquired ${lot.acquired}", style = valueStyle)
                        StillBody("${lot.quantity} shares · ${usd(lot.basis.toBigDecimal())} basis")
                    }
                }
            } else {
                if (filtered.isEmpty()) item { StillBody("No matching holdings for this date.") }
                items(filtered, key = { it.symbol }) { position ->
                    TextButton(onClick = { inspected = position }) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Text(position.symbol + " · " + position.name, modifier = Modifier.weight(1f))
                            Text(usd(position.value.toBigDecimal()))
                        }
                    }
                }
            }
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (file in PortfolioFile.entries) {
                        val hasRows = if (file == PortfolioFile.Holdings) ledger.holdings.isNotEmpty() else ledger.lots.isNotEmpty()
                        TextButton(enabled = hasRows && !busy, onClick = { kind = file; create.launch("sakina-${file.name.lowercase()}.csv") }) { Text("Export all ${file.name.lowercase()}") }
                    }
                }
                TextButton(enabled = !busy, onClick = { clearing = true }) { Text("Remove imported portfolio") }
            }
        }
    }

    preview?.let { file ->
        val isHoldings = file.holdings.isNotEmpty()
        StillDialog("Review import", onDismiss = { if (!busy) preview = null }, confirm = StillAction("Import", {
            run {
                store.import(file)
                preview = null
                selectedAccount = file.holdings.firstOrNull()?.account ?: file.lots.first().account
                selectedDate = ""
                status = "Saved on this phone."
            }
        }, enabled = !busy)) {
            if (isHoldings) {
                StillBody("${file.holdings.size} holdings. Replaces each account and date included in this file.")
                file.holdings.take(3).forEach { StillBody("${it.date} · ${it.account} · ${it.symbol} · ${usd(it.value.toBigDecimal())}") }
            } else {
                StillBody("${file.lots.size} lots. Replaces lots for each matching account, date and symbol.")
                file.lots.take(3).forEach { StillBody("${it.account} · ${it.symbol} · acquired ${it.acquired} · ${it.quantity} shares") }
            }
        }
    }
    inspected?.let { p ->
        StillDialog(p.symbol, onDismiss = { inspected = null }, confirm = StillAction("Close", { inspected = null }), dismiss = null) {
            StillBody("${p.name} · ${p.account} · ${p.date}")
            StillBody(p.group + " · " + p.assetClass)
            StillBody("Market value · " + usd(p.value.toBigDecimal()))
            p.quantity?.let { StillBody("Shares · $it") }
            p.basis?.let {
                StillBody("Cost basis · " + usd(it.toBigDecimal()))
                StillBody("Unrealized gain/loss · " + usd(p.value.toBigDecimal() - it.toBigDecimal()))
            }
            val previous = holdings.filter { it.symbol == p.symbol && it.date < p.date }.maxByOrNull { it.date }
            previous?.let {
                val change = p.value.toBigDecimal() - it.value.toBigDecimal()
                StillBody("Change since ${it.date} · " + usd(change))
                if (p.flows != null && it.flows != null) {
                    val net = p.flows.toBigDecimal() - it.flows.toBigDecimal()
                    StillBody("Net flows · " + usd(net))
                    StillBody("Change excluding flows · " + usd(change - net))
                }
            }
            val matched = lots.filter { it.date == p.date && it.symbol == p.symbol }.sortedBy { it.acquired }
            StillBody("${matched.size} open lots")
            matched.forEach { StillBody("${it.acquired} · ${it.quantity} shares · ${usd(it.basis.toBigDecimal())} basis") }
        }
    }
    if (clearing) StillDialog("Remove imported portfolio?", onDismiss = { clearing = false }, confirm = StillAction("Remove", {
        run { store.clear(); clearing = false; status = "Removed imported holdings and lots." }
    }, StillButtonKind.Danger, enabled = !busy)) {
        StillBody("This removes the holdings and tax lots saved in Sakina on this phone.")
    }
}

@Composable
private fun PortfolioChoice(label: String, selected: String, options: List<String>, onChoose: (String) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        TextButton(onClick = { expanded = true }) { Text("$label · $selected ▾") }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            options.forEach { option -> DropdownMenuItem(text = { Text(option) }, onClick = { onChoose(option); expanded = false }) }
        }
    }
}
