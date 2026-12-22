package io.abbasi.sakina.rune

import androidx.test.ext.junit.runners.AndroidJUnit4
import java.lang.reflect.Modifier
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.awaitCancellation
import org.junit.After
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NanoTest {
    private val ids = mutableListOf<Long>()
    private val prompt = "Fictional question 🐈"
    private val clients = AtomicInteger()
    private val answers = AtomicInteger()
    private val closed = CountDownLatch(1)

    private fun useClient(
        ready: suspend () -> Boolean = { true },
        generate: suspend (String) -> String? = { it },
    ) {
        FakeNano.factory = {
            clients.incrementAndGet()
            object : NanoClient {
                override suspend fun available(): Boolean = ready()
                override suspend fun answer(prompt: String): String? {
                    answers.incrementAndGet()
                    return generate(prompt)
                }
                override fun close() = closed.countDown()
            }
        }
    }

    private fun ask(): Long = DaybookBridge.nanoStart(prompt).also {
        assertTrue(it > 0)
        ids.add(it)
    }

    private fun result(id: Long): String {
        repeat(200) {
            DaybookBridge.nanoPoll(id)?.let { return it }
            Thread.sleep(10)
        }
        error("Missing Nano reply")
    }

    @After fun close() {
        ids.forEach { DaybookBridge.nanoFinish(it) }
        FakeNano.factory = null
    }

    @Test fun explicitQuestionChecksStatusAndClosesClient() {
        val bridge = DaybookBridge::class.java
        for ((name, input, output) in listOf(
            Triple("nanoStart", String::class.java, Long::class.java),
            Triple("nanoPoll", Long::class.java, String::class.java),
            Triple("nanoFinish", Long::class.java, Void.TYPE),
        )) {
            val method = bridge.getMethod(name, input)
            assertTrue(Modifier.isStatic(method.modifiers))
            assertEquals(output, method.returnType)
        }
        useClient()
        assertEquals(0L, DaybookBridge.nanoStart(" "))
        assertEquals(0, clients.get())
        val id = ask()
        assertEquals("answer:$prompt", result(id))
        assertEquals(1, clients.get())
        assertEquals(1, answers.get())
        assertTrue(closed.await(2, TimeUnit.SECONDS))
        DaybookBridge.nanoFinish(id)
        assertEquals("expired", DaybookBridge.nanoPoll(id))
    }

    @Test fun unavailableModelNeverReceivesPrompt() {
        useClient(ready = { false })
        assertEquals("unavailable", result(ask()))
        assertEquals(0, answers.get())
        assertTrue(closed.await(2, TimeUnit.SECONDS))
    }

    @Test fun blankRepliesAndProviderErrorsAreNotAnswers() {
        useClient { "  " }
        val blank = ask()
        assertEquals("empty", result(blank))
        DaybookBridge.nanoFinish(blank)
        useClient { error("private details") }
        assertEquals("failed", result(ask()))
    }

    @Test fun cancelledStatusChecksCannotStartInference() {
        val started = CountDownLatch(1)
        val gate = CompletableDeferred<Boolean>()
        useClient(ready = { started.countDown(); gate.await() })
        val id = ask()
        assertTrue(started.await(2, TimeUnit.SECONDS))
        DaybookBridge.nanoFinish(id)
        gate.complete(true)
        assertTrue(closed.await(2, TimeUnit.SECONDS))
        assertEquals(0, answers.get())
        assertEquals("expired", result(id))
    }

    @Test fun cancellingGenerationReleasesClientAndDoesNotCancelTheNextQuestion() {
        val running = CountDownLatch(1)
        useClient { running.countDown(); awaitCancellation() }
        val first = ask()
        assertTrue(running.await(2, TimeUnit.SECONDS))
        assertEquals(0L, DaybookBridge.nanoStart("competing question"))
        assertNull(DaybookBridge.nanoPoll(first))
        DaybookBridge.nanoFinish(first)
        assertTrue(closed.await(2, TimeUnit.SECONDS))
        useClient()
        val second = ask()
        DaybookBridge.nanoFinish(first)
        assertEquals("answer:$prompt", result(second))
    }
}
