package org.myfastingapp.app.data

import android.content.Context
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.room.withTransaction
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.MyFastingAppContainer
import org.myfastingapp.app.domain.UserSettings

/**
 * Owner-initiated copy from the original app. The database stays under Room
 * (including WAL and schema migration), with no path shared across sandboxes.
 * Retry if DataStore changed during the snapshot. Never copy URI grants,
 * login details, private feeds, prompts, account tokens or backup settings.
 */
internal suspend fun Context.exportRuneTransfer(): String = withContext(Dispatchers.IO) {
    exportRuneTransfer((applicationContext as MyFastingAppApplication).container)
}

// The opt-in Rune host opens its own container, without starting legacy workers.
internal suspend fun Context.exportRuneTransfer(container: MyFastingAppContainer): String {
    val app = applicationContext
    val settingsBefore = app.myFastingAppSettings.data.first()
    val settings = container.settingsStore.settings.first()
    val sources = app.sources.data.first()
    val planner = SakinaPlanner(app)
    val feeds = PhoneFeeds(app)
    val tasks = planner.state.first().tasks
    val subscriptions = feeds.state.first()
    val journal = container.database.snapshotForRune(container.repository, settings)
    check(settingsBefore == app.myFastingAppSettings.data.first() && sources == app.sources.data.first()
        && tasks == planner.state.first().tasks && subscriptions == feeds.state.first())
    return encodeRuneTransfer(journal, tasks, sources, subscriptions, settings.skipStartNudgesOn?.toString())
}

internal suspend fun MyFastingAppDatabase.snapshotForRune(repository: FastRepository, settings: UserSettings) =
    withTransaction { repository.exportBackupJson(settings) }

internal fun encodeRuneTransfer(
    journal: String,
    tasks: List<PhoneTask>,
    sources: Preferences,
    subscriptions: FeedState,
    skipStartNudgesOn: String?,
): String {
    fun stored(key: String, empty: String) = Json.parseToJsonElement(sources[stringPreferencesKey(key)] ?: empty)
    fun quoteRows(quotes: List<Quote>) = buildJsonArray {
        for (quote in quotes) add(buildJsonObject {
            put("text", quote.text)
            put("credit", quote.credit)
            quote.landscape?.let { put("landscape", it) }
        })
    }
    val noteRecords = sources[stringPreferencesKey("notes")]?.let { Json.decodeFromString<List<PhoneNote>>(it) }.orEmpty()
    val markdown = tasksMarkdown(tasks)
    require(tasksFromMarkdown(markdown) == tasks)
    val data = buildJsonObject {
        put("format", "org.sakina.android.transfer")
        put("version", 1)
        put("journal", Json.parseToJsonElement(journal))
        put("tasksMarkdown", markdown)
        put("notes", buildJsonArray {
            for (note in noteRecords) add(buildJsonObject {
                put("title", note.title)
                put("body", note.body)
            })
        })
        put("statement", stored("statement", "[]"))
        put("balances", stored("balances", "[]"))
        put("portfolio", stored("portfolio_v1", "{}"))
        put("settings", stored("today_settings", "{}"))
        put("choices", stored("today_choices", "null"))
        put("extras", buildJsonObject {
            put("newsSources", buildJsonArray { subscriptions.sources.sorted().forEach { add(it) } })
            put("quotes", quoteRows(subscriptions.quotes))
            put("mixQuotes", subscriptions.mixQuotes)
            subscriptions.readingModule?.let { module ->
                put("readingModule", buildJsonObject {
                    put("name", module.name)
                    put("quotes", quoteRows(module.quotes))
                    put("readingPage", module.readingPage)
                })
            }
            skipStartNudgesOn?.let { put("skipStartNudgesOn", it) }
        })
    }.toString()
    require(data.toByteArray().size <= 64 * 1024 * 1024)
    return data
}
