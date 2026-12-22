package io.abbasi.sakina.rune

// No ML Kit dependency exists in the instrumentation APK.
internal object FakeNano {
    @Volatile var factory: (() -> NanoClient)? = null
}

internal fun nanoClient(): NanoClient = FakeNano.factory?.invoke() ?: object : NanoClient {
    override suspend fun available() = true
    override suspend fun answer(prompt: String) = "Fictional answer from the sandbox."
    override fun close() {}
}
