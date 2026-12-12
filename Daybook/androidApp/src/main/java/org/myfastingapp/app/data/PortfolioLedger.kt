package org.myfastingapp.app.data

import android.content.Context
import android.net.Uri
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import java.math.BigDecimal
import java.nio.ByteBuffer
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.ResolverStyle
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** Dated brokerage snapshots use the same keys, decimal precision, and replacement rules as SakinaCore. */
@Serializable
internal data class PortfolioPosition(
    val date: String, val account: String, val symbol: String, val name: String,
    val group: String, val assetClass: String, val value: String,
    val quantity: String? = null, val basis: String? = null, val flows: String? = null,
)

@Serializable
internal data class PortfolioLot(
    val date: String, val account: String, val symbol: String, val acquired: String,
    val quantity: String, val basis: String,
)

@Serializable
internal data class PortfolioLedger(
    val holdings: List<PortfolioPosition> = emptyList(),
    val lots: List<PortfolioLot> = emptyList(),
) {
    fun merged(file: PortfolioLedger): PortfolioLedger {
        val snapshots = file.holdings.mapTo(HashSet()) { it.account to it.date }
        val securities = file.lots.mapTo(HashSet()) { Triple(it.account, it.date, it.symbol) }
        return PortfolioLedger(
            holdings.filterNot { (it.account to it.date) in snapshots } + file.holdings,
            lots.filterNot { Triple(it.account, it.date, it.symbol) in securities } + file.lots,
        )
    }

    fun export(kind: PortfolioFile): String {
        val rows: List<List<String>> = when (kind) {
            PortfolioFile.Holdings -> listOf(listOf("Date", "Account", "Symbol", "Name", "Group", "Asset Class", "Market Value", "Quantity", "Cost Basis", "Cumulative Net Flows")) +
                holdings.sortedWith(compareBy({ it.date }, { it.account }, { it.symbol })).map {
                    listOf(it.date, it.account, it.symbol, it.name, it.group, it.assetClass).map(::textCell) +
                        listOf(it.value, it.quantity.orEmpty(), it.basis.orEmpty(), it.flows.orEmpty())
                }
            PortfolioFile.Lots -> listOf(listOf("Date", "Account", "Symbol", "Date Acquired", "Quantity", "Cost Basis")) +
                lots.sortedWith(compareBy({ it.date }, { it.account }, { it.symbol }, { it.acquired })).map {
                    listOf(it.date, it.account, it.symbol, it.acquired).map(::textCell) + listOf(it.quantity, it.basis)
                }
        }
        return rows.joinToString("\r\n", postfix = "\r\n") { it.joinToString(",") }
    }

    private fun textCell(value: String): String {
        val neutral = if (value.firstOrNull() in listOf('=', '+', '-', '@', '\t', '\r', '\n')) "'$value" else value
        return "\"" + neutral.replace("\"", "\"\"") + "\""
    }
}

internal enum class PortfolioFile { Holdings, Lots }

private val ledgerKey = stringPreferencesKey("portfolio_v1")
private val shortDate = DateTimeFormatter.ofPattern("M/d/uuuu", Locale.US).withResolverStyle(ResolverStyle.STRICT)
private val moneyFormat = Regex("""[+-]?(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]{1,2})?""")
private val quantityFormat = Regex("""[+-]?(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]{1,12})?""")

internal fun parsePortfolioCSV(text: String, kind: PortfolioFile, asOf: String? = null): PortfolioLedger {
    val records = csvRows(text.removePrefix("\uFEFF"))
    require(records.size >= 2) { "Include a header and at least one data record." }
    val columns = records.first().map { it.trim().lowercase() }
    require(columns.size == columns.distinct().size) { "Give each CSV column a unique name." }
    fun column(vararg choices: String): Int? = choices.firstNotNullOfOrNull { columns.indexOf(it).takeIf { i -> i >= 0 } }
    val day = column("date", "as of", "as of date")
    val account = column("account", "account name", "account number")
    val symbol = if (kind == PortfolioFile.Holdings) column("symbol", "ticker", "holding", "name", "description") else column("symbol", "ticker")
    val amount = column("market value", "current value", "value")
    val quantity = column("quantity", "shares")
    val cost = column("cost basis total", "cost basis", "basis")
    val flows = column("cumulative net flows")
    val title = column("name", "description", "holding")
    val group = column("group", "allocation group")
    val asset = column("asset class", "class")
    val acquired = column("acquired", "date acquired", "acquisition date")
    val currency = column("currency")

    if (kind == PortfolioFile.Holdings) {
        require(symbol != null && amount != null) { "Holdings need Symbol or Name and Market Value. Include Date and Account when available." }
    } else {
        require(listOf(day, account, symbol, acquired, quantity, cost).all { it != null }) {
            "Lots need Date, Account, Symbol, Date Acquired, Quantity and Cost Basis."
        }
    }
    val holdings = ArrayList<PortfolioPosition>()
    val lots = ArrayList<PortfolioLot>()
    val unique = mutableSetOf<Triple<String, String, String>>()
    records.drop(1).forEachIndexed { i, cells ->
        val row = cells.map { it.trim() }
        val error = "Check record ${i + 2}."
        require(row.size == columns.size) { "$error It has the wrong number of columns." }
        require(currency == null || row[currency].uppercase() == "USD") { "Choose USD data for this portfolio." }
        fun field(index: Int?, fallback: String = "") = index?.let { row[it].ifEmpty { fallback } } ?: fallback
        fun date(value: String): String = runCatching {
            LocalDate.parse(value, if ('/' in value) shortDate else DateTimeFormatter.ISO_LOCAL_DATE).toString()
        }.getOrElse { throw IllegalArgumentException("$error Choose an ISO or US date. Undated holdings need a statement date.") }
        fun number(index: Int?, shares: Boolean = false): BigDecimal? {
            var value = field(index)
            if (value.isEmpty() || value == "--") return null
            if (value.startsWith('(') && value.endsWith(')')) value = "-" + value.substring(1, value.lastIndex)
            value = if (value.startsWith("-$")) "-" + value.substring(2) else value.removePrefix("$")
            require(value.length < 30 && (if (shares) quantityFormat else moneyFormat).matches(value)) { "$error Invalid ${columns[index!!]}." }
            return value.replace(",", "").toBigDecimal()
        }
        val report = date(field(day, asOf.orEmpty()))
        val accountName = field(account, if (kind == PortfolioFile.Holdings) "Portfolio" else "")
        val security = field(symbol)
        require(accountName.isNotEmpty() && security.isNotEmpty()) { "$error Include an account and holding." }
        if (kind == PortfolioFile.Holdings) {
            val market = number(amount)
            require(market != null && market.signum() >= 0) { "$error Market value must be nonnegative." }
            require(unique.add(Triple(accountName, report, security))) { "$error Combine lots into one holding per account, symbol and date." }
            holdings += PortfolioPosition(report, accountName, security, field(title, security), field(group, "Investments"),
                field(asset, "Unclassified"), market.toPlainString(), number(quantity, true)?.toPlainString(), number(cost)?.toPlainString(), number(flows)?.toPlainString())
        } else {
            val bought = date(field(acquired))
            val shares = number(quantity, true)
            val basis = number(cost)
            require(bought <= report && shares != null && shares.signum() > 0 && basis != null && basis.signum() >= 0) {
                "$error Check the acquisition date, positive share count and nonnegative cost basis."
            }
            lots += PortfolioLot(report, accountName, security, bought, shares.toPlainString(), basis.toPlainString())
        }
    }
    return PortfolioLedger(holdings, lots)
}

internal class PortfolioStore(private val context: Context) {
    private val store = context.applicationContext.sources
    val ledger = store.data.map { prefs ->
        prefs[ledgerKey]?.let { Json.decodeFromString<PortfolioLedger>(it) } ?: PortfolioLedger()
    }.flowOn(Dispatchers.Default)

    suspend fun review(uri: Uri, kind: PortfolioFile, asOf: String): PortfolioLedger = withContext(Dispatchers.IO) {
        val bytes = context.contentResolver.openInputStream(uri)?.use { it.readNBytes(2_000_001) } ?: error("Could not open the selected file.")
        require(bytes.size <= 2_000_000) { "Choose a UTF-8 CSV under 2 MB." }
        val text = Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString()
        parsePortfolioCSV(text, kind, asOf)
    }

    suspend fun import(file: PortfolioLedger) {
        store.edit { prefs ->
            val before = prefs[ledgerKey]?.let { Json.decodeFromString<PortfolioLedger>(it) } ?: PortfolioLedger()
            prefs[ledgerKey] = Json.encodeToString(before.merged(file))
        }
    }

    suspend fun clear() { store.edit { it.remove(ledgerKey) } }

    suspend fun export(uri: Uri, kind: PortfolioFile, data: PortfolioLedger) = withContext(Dispatchers.IO) {
        val stream = context.contentResolver.openOutputStream(uri, "wt") ?: error("Could not open the selected destination.")
        stream.bufferedWriter(Charsets.UTF_8).use { it.write(data.export(kind)) }
    }
}
