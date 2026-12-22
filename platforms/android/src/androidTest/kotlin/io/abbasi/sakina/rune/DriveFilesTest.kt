package io.abbasi.sakina.rune

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.URLDecoder
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class DriveFilesTest {
    private val journal = """{"schemaVersion":4,"sessions":[],"weights":[{}],"mood":{"entries":[]}}""".toByteArray()
    private val folder = """{"id":"folder","name":"Daybook","mimeType":"application/vnd.google-apps.folder","shared":false,"ownedByMe":true,"trashed":false}"""
    private fun page(vararg rows: JSONObject) = JSONObject().put("files", JSONArray().also {
        for (row in rows) it.put(row)
    }).toString().toByteArray()
    private fun file(id: String, name: String = "daybook-backup.json") =
        JSONObject().put("id", id).put("name", name).put("parents", JSONArray().put("folder"))
            .put("mimeType", "application/json").put("modifiedTime", "2026-01-02T10:30:00Z")
            .put("version", "7").put("ownedByMe", true).put("shared", false).put("trashed", false)

    @Test fun cancellationDuringConnectOrWriteStopsRemainingBytes() {
        val attempt = DriveWrite()
        val output = ByteArrayOutputStream()
        assertThrows(DriveRefusal::class.java) {
            attempt.write(output, journal) { false }
        }
        assertEquals(0, output.size())
        assertTrue(attempt.canRetry)
        var checks = 0
        assertThrows(DriveRefusal::class.java) {
            attempt.write(output, ByteArray(65536)) { ++checks == 1 }
        }
        assertTrue(output.size() in 1..65535)
        assertFalse(attempt.canRetry)
    }

    @Test fun neverAutomaticallyRetriesAnUncertainPost() {
        val attempt = DriveWrite()
        val output = object : ByteArrayOutputStream() {
            override fun write(buffer: ByteArray, off: Int, len: Int) {
                throw IOException("reply interrupted")
            }
        }
        assertThrows(IOException::class.java) { attempt.write(output, journal) { true } }
        assertFalse(attempt.canRetry)
        val sent = DriveWrite()
        val copy = ByteArrayOutputStream()
        sent.write(copy, journal) { true }
        assertArrayEquals(journal, copy.toByteArray())
        assertFalse(sent.canRetry)
    }

    @Test fun checksAccountBeforeTransfer() {
        val api = DriveFiles { path, body, _ ->
            assertTrue(path.startsWith("about?fields=user("))
            assertNull(body)
            """{"user":{"permissionId":"A","emailAddress":"test@example.invalid"}}""".toByteArray()
        }
        assertEquals("test@example.invalid", api.account().label)
        api.requireAccount("A")
        assertEquals("account", assertThrows(DriveRefusal::class.java) { api.requireAccount("B") }.reason)
    }

    @Test fun onlyListsPrivateBackupsAndRejectsChangedVersions() {
        val dated = "daybook-backup-20261221T185004Z-00000000-1111-2222-3333-444444444444.json"
        var version = "7"
        var reads = 0
        val api = DriveFiles { path, body, _ ->
            assertNull(body)
            when {
                path.startsWith("files?") && "pageToken=abc" in path -> page(file("dated", dated))
                path.startsWith("files?") && "'root' in parents" in URLDecoder.decode(path, "UTF-8") ->
                    page(JSONObject(folder))
                path.startsWith("files?") -> JSONObject(String(page(
                    file("legacy"), file("bad/link"), file("private", "unrelated.json"),
                    file("trash").put("trashed", true), file("shared").put("shared", true),
                    file("elsewhere").put("parents", JSONArray().put("outside")),
                    file("someone").put("ownedByMe", false),
                ))).put("nextPageToken", "abc").toString().toByteArray()
                path == "files/legacy?alt=media" -> { reads++; journal }
                path == "files/legacy?fields=version" -> JSONObject().put("version", version).toString().toByteArray()
                else -> error("Unexpected access")
            }
        }
        assertEquals(listOf("legacy","dated"), api.copies().map { it.id })
        assertThrows(DriveRefusal::class.java) { api.download("elsewhere", "7") }
        assertThrows(DriveRefusal::class.java) { api.download("legacy", "8") }
        assertEquals(0, reads)
        assertEquals(String(journal), api.download("legacy", "7"))
        version = "8"
        assertThrows(DriveRefusal::class.java) { api.download("legacy", "7") }
    }

    @Test fun createsANewCopyAndRequiresExactReadback() {
        var verified = true
        var created = 0
        val names = mutableSetOf<String>()
        val api = DriveFiles { path, body, type ->
            when {
                path.startsWith("files?spaces") -> page(JSONObject(folder))
                path.startsWith("files/folder?fields") -> folder.toByteArray()
                path == "upload/files?uploadType=multipart&fields=id" -> {
                    assertTrue(type.startsWith("multipart/related; boundary="))
                    val parts = String(requireNotNull(body)).split("\r\n")
                    val meta = JSONObject(parts[3])
                    names.add(meta.getString("name"))
                    assertEquals("folder", meta.getJSONArray("parents").getString(0))
                    assertEquals(String(journal), parts[7])
                    created++
                    """{"id":"new"}""".toByteArray()
                }
                path == "files/new?alt=media" -> if (verified) journal else "bad".toByteArray()
                else -> error("Unexpected write")
            }
        }
        api.upload(journal, 123) { true }
        verified = false
        assertEquals("verify", assertThrows(DriveRefusal::class.java) {
            api.upload(journal, 123) { true }
        }.reason)
        assertEquals(2, created)
        assertEquals(2, names.size)
    }

    @Test fun refusesSharedFoldersEmptySnapshotsAndRevokedUploads() {
        var shared = false
        val api = DriveFiles { path, body, _ ->
            assertNull(body)
            when {
                path.startsWith("files?spaces") -> page(JSONObject(folder))
                path.startsWith("files/folder?fields") -> JSONObject(folder).put("shared", shared).toString().toByteArray()
                else -> error("Must not upload")
            }
        }
        val empty = """{"schemaVersion":4,"sessions":[],"weights":[]}""".toByteArray()
        assertThrows(DriveRefusal::class.java) { api.upload(empty, 1) { true } }
        assertThrows(IllegalArgumentException::class.java) { api.upload(ByteArray(DRIVE_LIMIT + 1), 1) { true } }
        var active = true
        assertThrows(DriveRefusal::class.java) { api.upload(journal, 1) { active.also { active = false } } }
        shared = true
        assertThrows(DriveRefusal::class.java) { api.upload(journal, 1) { true } }
    }

    @Test fun rejectsIncompleteAndCyclicPagesBeforeCreatingAnything() {
        for (extra in listOf(""""nextPageToken":"cycle"""", """"incompleteSearch":true""")) {
            val api = DriveFiles { _, body, _ ->
                assertNull(body)
                """{"files":[],$extra}""".toByteArray()
            }
            assertThrows(IllegalStateException::class.java) { api.upload(journal, 1) { true } }
        }
    }
}
