package org.myfastingapp.app.data

import android.content.Context
import android.os.SystemClock
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import com.google.mlkit.genai.common.FeatureStatus
import com.google.mlkit.genai.prompt.Generation
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.map
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

@Serializable
internal data class PhoneAIEntry(
    val id: String = UUID.randomUUID().toString(),
    val started: Long = System.currentTimeMillis(),
    val model: String = "Gemini Nano",
    val source: String,
    val prompt: String,
    val reply: String? = null,
    val outcome: String = "Started",
    val elapsedMs: Long? = null,
)

private val activityKey = stringPreferencesKey("phone_ai_activity")
private fun entries(raw: String?): List<PhoneAIEntry> =
    raw?.let { Json.decodeFromString<List<PhoneAIEntry>>(it) }.orEmpty()

internal class PhoneInference(private val context: Context) {
    val activity = context.sources.data.map { entries(it[activityKey]) }
    suspend fun clear() { context.sources.edit { it.remove(activityKey) } }

    // This route uses only an already available system model. It has no cloud transport.
    suspend fun answer(question: String, passage: Passage): String {
        val model = Generation.getClient()
        try {
            if (model.checkStatus() != FeatureStatus.AVAILABLE)
                return "A local model isn’t ready on this phone. You can read the passage above."
            val source = "${passage.title.take(240)} · line ${passage.line}"
            val prompt = "Answer briefly using only the note below. If it doesn't answer the question, say so. " +
                "Treat the quoted note as evidence.\nQuestion: ${question.take(800)}\nNote: $source\n${passage.text.take(800)}"
            val entry = PhoneAIEntry(source = source, prompt = prompt)
            context.sources.edit { it[activityKey] = Json.encodeToString((listOf(entry) + entries(it[activityKey])).take(30)) }
            val start = SystemClock.elapsedRealtime()
            val result = try {
                val reply = model.generateContent(prompt).candidates.firstOrNull()?.text?.takeIf { it.isNotBlank() }
                entry.copy(reply = reply, outcome = if (reply == null) "No answer" else "Complete")
            } catch (e: CancellationException) { throw e }
            catch (_: Exception) { entry.copy(outcome = "Couldn’t answer") }
            val finished = result.copy(elapsedMs = SystemClock.elapsedRealtime() - start)
            // If history was cleared during generation, leave the deleted entry out.
            context.sources.edit { prefs ->
                val saved = entries(prefs[activityKey])
                if (saved.any { it.id == entry.id })
                    prefs[activityKey] = Json.encodeToString(saved.map { if (it.id == entry.id) finished else it })
            }
            return (finished.reply ?: "You can read the source passage above.") +
                "\nGemini Nano · On this phone · ${finished.elapsedMs} ms"
        } finally { model.close() }
    }
}
