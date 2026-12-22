package io.abbasi.sakina.rune

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PhoneTreeTest {
    private fun file(id: String) = Entry(id, "$id.md", false, 321)
    private fun folder(id: String) = Entry(id, id, true, 0)

    private class Synthetic(
        val rows: Map<String, List<Entry>>,
        val contents: (String) -> ByteArray = { it.toByteArray() },
    ) : TreeSource {
        val reads = mutableListOf<String>()
        override fun children(id: String, visit: (Entry) -> Boolean) {
            for (item in rows.getValue(id)) if (!visit(item)) break
        }
        override fun bytes(id: String): ByteArray {
            reads.add(id)
            return contents(id)
        }
    }

    @Test fun excludesPrivatePathsCyclesAndTasksAndNeverTreatsRowNamesAsPaths() {
        val provider = Synthetic(mapOf(
            "root" to listOf(folder("Work"), folder("Private"), folder("AI"), file(".secret"),
                file("a/b"), file("Sakina Tasks"), file("Sakina Coach - data"), file("README").copy(name="file.txt")),
            "Work" to listOf(folder("root"), file("Study"), file("Study")),
        ))
        val result = JSONObject(requireNotNull(readTree(provider, "root") { true }))
        assertEquals(listOf("Study"), provider.reads)
        val note = result.getJSONArray("notes").getJSONObject(0)
        assertEquals("Phone folder/Work/Study.md", note.getString("path"))
        assertEquals("Study", note.getString("body"))
        assertEquals(321, note.getInt("modified"))
    }

    @Test fun revokedGrantDropsCompleteListingIncludingPreviouslyReadNotes() {
        val provider = Synthetic(mapOf("root" to listOf(file("a"), file("b"))))
        assertNull(readTree(provider, "root") { false })
        assertTrue(provider.reads.isEmpty())
        assertNull(readTree(provider, "root") { provider.reads.size < 2 })
        assertEquals(2, provider.reads.size)
        val denied = Synthetic(provider.rows) { throw SecurityException() }
        assertNull(readTree(denied, "root") { true })
    }

    @Test fun reportsInvalidUtf8OversizeAndMissingFiles() {
        val provider = Synthetic(mapOf("root" to listOf(file("large"), file("invalid"), file("gone"), file("ok")))) {
            when (it) {
                "large" -> ByteArray(256001)
                "invalid" -> byteArrayOf(-1)
                "gone" -> throw java.io.IOException()
                else -> "🤝".toByteArray()
            }
        }
        val result = JSONObject(requireNotNull(readTree(provider, "root") { true }))
        assertEquals(3, result.getInt("skipped"))
        assertEquals("🤝", result.getJSONArray("notes").getJSONObject(0).getString("body"))
    }

    @Test fun capsFileCountAndReadBudget() {
        val rows = mapOf("root" to (1..501).map { file("item$it") })
        for (size in listOf(16, 256000)) {
            val provider = Synthetic(rows) { ByteArray(size) { 65 } }
            val result = JSONObject(requireNotNull(readTree(provider, "root") { true }))
            assertTrue(result.getBoolean("limited"))
            assertEquals(if (size == 16) 500 else 65, provider.reads.size)
        }
    }
}
