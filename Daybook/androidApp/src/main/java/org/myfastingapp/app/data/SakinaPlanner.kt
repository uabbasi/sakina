package org.myfastingapp.app.data

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import java.net.URI
import java.util.UUID
import kotlinx.coroutines.flow.map
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

private val Context.sakinaPlanner by preferencesDataStore("sakina_planner")
private val tasksKey = stringPreferencesKey("tasks")
private val macKey = stringPreferencesKey("mac_origin")

@Serializable
internal data class PhoneTask(val id: String, val title: String, val done: Boolean = false)

internal data class PhonePlanner(val tasks: List<PhoneTask>, val macOrigin: String?)

internal class SakinaPlanner(context: Context) {
    private val store = context.applicationContext.sakinaPlanner

    val state = store.data.map { prefs ->
        PhonePlanner(readTasks(prefs[tasksKey]), prefs[macKey]?.let(::privateMacOrigin))
    }

    suspend fun add(title: String) {
        val trimmed = title.trim()
        require(validTaskTitle(trimmed))
        changeTasks { it + PhoneTask(UUID.randomUUID().toString(), trimmed) }
    }

    suspend fun merge(incoming: List<PhoneTask>) = changeTasks { current ->
        (current + incoming).associateBy { it.id }.values.toList()
    }

    suspend fun complete(id: String, done: Boolean) = changeTasks { tasks ->
        tasks.map { if (it.id == id) it.copy(done = done) else it }
    }

    suspend fun setMacOrigin(origin: String?) {
        store.edit {
            if (origin == null) it.remove(macKey)
            else it[macKey] = requireNotNull(privateMacOrigin(origin))
        }
    }

    private suspend fun changeTasks(change: (List<PhoneTask>) -> List<PhoneTask>) {
        store.edit { it[tasksKey] = Json.encodeToString(change(readTasks(it[tasksKey]))) }
    }

    private fun readTasks(json: String?): List<PhoneTask> =
        if (json == null) emptyList() else Json.decodeFromString(json)
}

/** Same private HTTPS origins accepted by SakinaCore's PhoneServer. */
internal fun privateMacOrigin(input: String): String? {
    val uri = runCatching { URI(input.trim()) }.getOrNull() ?: return null
    val host = uri.host?.lowercase() ?: return null
    if (uri.scheme != "https" || !host.endsWith(".ts.net") || host.length > 253 ||
        uri.rawUserInfo != null || uri.rawFragment != null || uri.rawQuery != null ||
        uri.rawPath !in listOf("", "/") || uri.rawAuthority.endsWith(":")
    ) return null
    val port = uri.port
    if (port != -1 && port !in 1..65535) return null
    return "https://$host" + if (port in listOf(-1, 443)) "" else ":$port"
}

private val taskRow = Regex("""^- \[([ xX])\] (.+) <!-- sakina-task:([A-Fa-f0-9]{8}-[A-Fa-f0-9]{4}-[A-Fa-f0-9]{4}-[A-Fa-f0-9]{4}-[A-Fa-f0-9]{12}) -->\s*$""")
internal fun validTaskTitle(title: String) = title.isNotBlank() && title.length <= 300 &&
    title.none { it.isISOControl() || it in "\u0085\u2028\u2029" } && !title.contains("<!-- sakina-task:", true)

internal fun tasksMarkdown(tasks: List<PhoneTask>): String = buildString {
    appendLine("# Sakina Tasks")
    for (task in tasks) appendLine("- [${if (task.done) "x" else " "}] ${task.title} <!-- sakina-task:${task.id} -->")
}

internal fun tasksFromMarkdown(text: String): List<PhoneTask> {
    var fence: String? = null
    val result = linkedMapOf<String, PhoneTask>()
    for (line in text.lineSequence()) {
        val token = line.trimStart().takeWhile { it == '`' || it == '~' }
        if (fence != null) {
            if (token.startsWith(fence) && line.trim() == token) fence = null
            continue
        }
        if (token.length >= 3 && token.all { it == token[0] }) { fence = token; continue }
        val match = taskRow.matchEntire(line) ?: continue
        val (mark, title, uuid) = match.destructured
        val id = UUID.fromString(uuid).toString()
        require(validTaskTitle(title) && id !in result)
        result[id] = PhoneTask(id, title, mark.equals("x", true))
    }
    return result.values.toList()
}
