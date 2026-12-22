package io.abbasi.sakina.rune

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

internal interface NanoClient : AutoCloseable {
    suspend fun available(): Boolean
    suspend fun answer(prompt: String): String?
}

/** Called only by Rune's explicit Ask worker. The status check and inference
 * run on the same short-lived client, with no download or network fallback. */
internal object NanoRequests {
    private class Question(val id: Long) {
        lateinit var job: Job
        @Volatile var reply: String? = null
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var next = 0L
    private var current: Question? = null

    @Synchronized fun start(prompt: String): Long {
        if (current != null || prompt.isBlank()) return 0
        val question = Question(++next)
        question.job = scope.launch {
            question.reply = try {
                nanoClient().use { model ->
                    if (!model.available()) return@use "unavailable"
                    ensureActive()
                    val text = model.answer(prompt)
                    ensureActive()
                    if (text.isNullOrBlank()) "empty" else "answer:$text"
                }
            } catch (_: Exception) {
                // Do not log provider details or pass them back as model output.
                "failed"
            }
        }
        current = question
        return question.id
    }

    @Synchronized fun poll(id: Long): String? {
        val question = current?.takeIf { it.id == id } ?: return "expired"
        return question.reply
    }

    @Synchronized fun finish(id: Long) {
        val question = current?.takeIf { it.id == id } ?: return
        current = null
        question.job.cancel()
    }
}
