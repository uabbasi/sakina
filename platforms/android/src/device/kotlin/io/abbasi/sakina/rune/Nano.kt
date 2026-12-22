package io.abbasi.sakina.rune

import com.google.mlkit.genai.common.FeatureStatus
import com.google.mlkit.genai.prompt.Generation

internal fun nanoClient(): NanoClient = object : NanoClient {
    private val model = Generation.getClient()
    override suspend fun available() = model.checkStatus() == FeatureStatus.AVAILABLE
    override suspend fun answer(prompt: String) =
        model.generateContent(prompt).candidates.firstOrNull()?.text
    override fun close() = model.close()
}
