package org.myfastingapp.app.data

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import java.math.BigDecimal
import java.nio.ByteBuffer
import java.text.NumberFormat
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

internal enum class ImportKind { Markdown, Transactions, Balances }

@Serializable
internal data class PhoneNote(val source: String, val title: String, val body: String)

@Serializable
internal data class LedgerRow(
    val date: String,
    val name: String,
    val dollars: String,
    val type: String = "",
    val category: String = "",
    val account: String = "",
) {
    val amount get() = dollars.toBigDecimal()
    val expense get() = when (type.lowercase()) {
        "transfer", "income" -> BigDecimal.ZERO
        "expense" -> -amount
        else -> (-amount).max(BigDecimal.ZERO)
    }
    val income get() = when (type.lowercase()) {
        "transfer", "expense" -> BigDecimal.ZERO
        "income" -> amount
        else -> amount.max(BigDecimal.ZERO)
    }
}

internal data class ReviewedFile(val kind: ImportKind, val name: String, val source: String, val rows: List<LedgerRow> = emptyList(), val markdown: String = "")
internal data class Passage(val title: String, val line: Int, val text: String)

internal val Context.sources by preferencesDataStore("sakina_phone_sources")
private val notesKey = stringPreferencesKey("notes")
private val statementKey = stringPreferencesKey("statement")
private val balancesKey = stringPreferencesKey("balances")

internal class PhoneSources(private val context: Context) {
    private val store = context.applicationContext.sources
    val notes = store.data.map { decode<PhoneNote>(it[notesKey]) }.flowOn(Dispatchers.Default)
    val transactions = store.data.map { decode<LedgerRow>(it[statementKey]) }.flowOn(Dispatchers.Default)
    val balances = store.data.map { decode<LedgerRow>(it[balancesKey]) }.flowOn(Dispatchers.Default)

    suspend fun review(uri: Uri, kind: ImportKind): ReviewedFile = withContext(Dispatchers.IO) {
        val resolver = context.contentResolver
        val name = resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: "Selected file"
        val limit = if (kind == ImportKind.Markdown) 256_000 else 2_000_000
        val bytes = resolver.openInputStream(uri)?.use { it.readNBytes(limit + 1) } ?: error("Could not read the selected file.")
        require(bytes.size <= limit) { "Choose a file smaller than ${limit / 1000} KB." }
        val text = Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString().removePrefix("\uFEFF")
        if (kind == ImportKind.Markdown) {
            require(name.substringAfterLast('.').lowercase() in setOf("md", "markdown", "txt")) { "Choose a Markdown or plain text note." }
            require(text.isNotBlank() && '\u0000' !in text) { "Choose a text note with some content." }
            ReviewedFile(kind, name, uri.toString(), markdown = text)
        } else ReviewedFile(kind, name, uri.toString(), rows = readLedger(text, kind))
    }

    suspend fun import(file: ReviewedFile) {
        store.edit { prefs ->
            when (file.kind) {
                ImportKind.Markdown -> {
                    val existing = decode<PhoneNote>(prefs[notesKey]).filter { it.source != file.source }
                    val updated = listOf(PhoneNote(file.source, file.name, file.markdown)) + existing
                    prefs[notesKey] = Json.encodeToString(updated)
                }
                ImportKind.Transactions -> prefs[statementKey] = Json.encodeToString(file.rows)
                ImportKind.Balances -> {
                    val entries = decode<LedgerRow>(prefs[balancesKey]) + file.rows
                    prefs[balancesKey] = Json.encodeToString(entries.associateBy { it.account to it.date }.values.toList())
                }
            }
        }
    }

    private inline fun <reified T> decode(text: String?): List<T> =
        if (text == null) emptyList() else Json.decodeFromString(text)
}

private val word = Regex("[\\p{L}\\p{N}]+")
private val stopWords = setOf("a", "an", "and", "are", "be", "did", "do", "does", "for", "how", "i", "in", "is", "it", "my", "of", "on", "the", "to", "was", "we", "what", "when", "where", "which", "who", "with")

internal fun findPassages(notes: List<PhoneNote>, question: String): List<Passage> {
    val terms = word.findAll(question.lowercase()).map { it.value }.toSet() - stopWords
    if (terms.isEmpty()) return emptyList()
    return notes.flatMap { note ->
        note.body.lineSequence().mapIndexedNotNull { index, line ->
            val words = word.findAll(line.lowercase()).map { it.value }.toSet()
            val score = terms.count(words::contains)
            if (score == 0) null else score to Passage(note.title, index + 1, line.trim())
        }.sortedByDescending { it.first }.take(5).toList()
    }.sortedByDescending { it.first }.take(5).map { it.second }
}

private val amountPattern = Regex("""[+-]?(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]{1,2})?""")
private val usDate = DateTimeFormatter.ofPattern("M/d/uuuu", Locale.US).withResolverStyle(ResolverStyle.STRICT)

internal fun readLedger(text: String, kind: ImportKind): List<LedgerRow> {
    val records = csvRows(text)
    require(records.size >= 2) { "Include a heading row and at least one record." }
    val columns = records.first().map { it.trim().lowercase() }
    require(columns.distinct().size == columns.size) { "Give each column a different name." }
    fun index(vararg names: String): Int = names.firstNotNullOfOrNull { columns.indexOf(it).takeIf { n -> n >= 0 } } ?: -1
    val transactions = kind == ImportKind.Transactions
    val day = if (transactions) index("date") else index("date", "as of")
    val title = if (transactions) index("description", "payee", "merchant") else index("account", "account name")
    val value = if (transactions) index("amount") else index("signed balance", "balance", "amount")
    require(day >= 0 && title >= 0 && value >= 0) {
        if (transactions) "Use Date, Description and Amount columns." else "Use Date, Account and Balance columns."
    }
    val type = if (transactions) index("type") else index("class", "account class")
    val account = if (transactions) index("account") else index("account id")
    val category = index("category")
    val currency = index("currency")
    val seen = mutableSetOf<Pair<String, String>>()
    return records.drop(1).mapIndexed { n, raw ->
        val row = raw.map { it.trim() }
        val problem = "Check record ${n + 2} in the CSV."
        require(row.size == columns.size && row[title].isNotEmpty()) { problem }
        require(currency < 0 || row[currency].uppercase() == "USD") { "Only USD records are supported." }
        val date = runCatching {
            LocalDate.parse(row[day], if ('/' in row[day]) usDate else DateTimeFormatter.ISO_LOCAL_DATE)
        }.getOrNull() ?: throw IllegalArgumentException(problem)
        var amountText = row[value]
        if (amountText.startsWith('(') && amountText.endsWith(')')) amountText = "-" + amountText.drop(1).dropLast(1)
        amountText = amountText.removePrefix("$").replaceFirst(Regex("""^\-\$"""), "-")
        require(amountText.length < 30 && amountPattern.matches(amountText)) { problem }
        var amount = amountText.replace(",", "").toBigDecimal()
        val classification = row.getOrNull(type).orEmpty()
        val accountName = row.getOrNull(account).orEmpty().ifBlank { if (transactions) "" else row[title] }
        if (!transactions) {
            require(seen.add(accountName to date.toString())) { "Keep one balance per account per date." }
            if (columns[value] != "signed balance" && classification.lowercase() in setOf("liability", "liabilities")) amount = -amount.abs()
        }
        LedgerRow(date.toString(), row[title], amount.toPlainString(), classification, row.getOrNull(category).orEmpty(), accountName)
    }
}

internal fun csvRows(text: String): List<List<String>> {
    val result = mutableListOf<List<String>>()
    var row = mutableListOf<String>()
    val field = StringBuilder()
    var quoted = false
    var closed = false
    fun endField() {
        row.add(field.toString())
        require(row.size <= 200) { "A record has too many columns." }
        field.setLength(0)
        closed = false
    }
    fun endRow() {
        endField()
        if (row.any { it.isNotBlank() }) result.add(row)
        require(result.size <= 10_001) { "Choose up to 10,000 records." }
        row = mutableListOf()
    }
    var i = 0
    while (i < text.length) {
        val c = text[i++]
        when {
            quoted && c == '"' && text.getOrNull(i) == '"' -> { field.append('"'); i++ }
            quoted && c == '"' -> { quoted = false; closed = true }
            quoted -> field.append(c)
            c == ',' -> endField()
            c == '\n' || c == '\r' -> { endRow(); if (c == '\r' && text.getOrNull(i) == '\n') i++ }
            !closed && field.isEmpty() && c == '"' -> quoted = true
            closed || c == '"' -> throw IllegalArgumentException("Check the quotation marks in the CSV.")
            else -> field.append(c)
        }
        require(field.length <= 32_768) { "A CSV field is too long." }
    }
    require(!quoted) { "The last quoted field is incomplete." }
    endRow()
    return result
}

internal fun usd(value: BigDecimal): String = NumberFormat.getCurrencyInstance(Locale.US).format(value)
internal fun latestBalances(rows: List<LedgerRow>): List<LedgerRow> =
    rows.groupBy { it.account }.values.map { account -> account.maxBy { it.date } }.sortedBy { it.name }
