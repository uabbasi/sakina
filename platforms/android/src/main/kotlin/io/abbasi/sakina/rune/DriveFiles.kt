package io.abbasi.sakina.rune

import java.io.OutputStream
import java.net.URLEncoder
import java.nio.ByteBuffer
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

internal const val DRIVE_LIMIT = 4 * 1024 * 1024
private const val FOLDER = "application/vnd.google-apps.folder"
private const val JSON = "application/json"
private val idPattern = Regex("[a-zA-Z0-9_-]{1,256}")
private val namePattern = Regex("""daybook-backup(?:-[0-9]{8}T[0-9]{6}Z-[a-f0-9-]{36})?\.json""")
private val stamp = DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss'Z'", java.util.Locale.ROOT).withZone(ZoneOffset.UTC)

internal class DriveRefusal(val reason: String) : Exception()

// Opening the TLS output stream can block while the grant is revoked.
// Once a POST may have reached Drive, retrying can create a duplicate copy.
internal class DriveWrite {
    var canRetry = true
        private set

    fun write(stream: OutputStream, data: ByteArray, active: () -> Boolean) {
        var offset = 0
        while (offset < data.size) {
            if (!active()) throw DriveRefusal("cancelled")
            val count = minOf(16 * 1024, data.size - offset)
            canRetry = false
            stream.write(data, offset, count)
            offset += count
        }
    }
}

internal data class DriveAccount(val id: String, val label: String)
internal data class DriveCopy(val id: String, val name: String, val version: String, val modified: String) {
    fun json(): JSONObject = JSONObject().put("id", id).put("name", name)
        .put("version", version).put("modified", modified)
}

/** Null body means GET. The only writes are POST creates. No existing file
 * (including the single-copy Daybook backup) is ever patched or deleted. */
internal fun interface DriveTransport {
    fun request(path: String, body: ByteArray?, type: String): ByteArray
}

internal class DriveFiles(private val http: DriveTransport) {
    private fun get(path: String) = JSONObject(http.request(path, null, JSON).decodeToString())
    private fun newId(response: ByteArray) = JSONObject(response.decodeToString())
        .getString("id").also { require(idPattern.matches(it)) }

    fun account(): DriveAccount {
        val user = get("about?fields=user(permissionId,emailAddress,displayName)").getJSONObject("user")
        val label = user.optString("emailAddress").ifBlank {
            user.getString("displayName") + " · " + user.getString("permissionId").takeLast(6)
        }
        return DriveAccount(user.getString("permissionId").also { require(idPattern.matches(it)) },
            label.also { require(it.isNotBlank() && it.length <= 320 && it.none(Char::isISOControl)) })
    }

    fun requireAccount(expected: String) {
        if (account().id != expected) throw DriveRefusal("account")
    }

    private fun list(query: String): List<JSONObject> {
        val result = mutableListOf<JSONObject>()
        var cursor = ""
        val pages = mutableSetOf<String>()
        do {
            check(pages.size < 50 && pages.add(cursor))
            val fields = "nextPageToken,incompleteSearch,files(id,name,mimeType,version,modifiedTime,parents,trashed,ownedByMe,shared)"
            val suffix = if (cursor.isEmpty()) "" else "&pageToken=" + URLEncoder.encode(cursor, "UTF-8")
            val page = get("files?spaces=drive&pageSize=100&fields=$fields&q=" +
                URLEncoder.encode("$query and trashed=false", "UTF-8") + suffix)
            check(!page.optBoolean("incompleteSearch"))
            val rows = page.getJSONArray("files")
            for (i in 0 until rows.length()) {
                val file = rows.getJSONObject(i)
                if (file.getBoolean("ownedByMe") && !file.getBoolean("shared") &&
                    !file.getBoolean("trashed") && idPattern.matches(file.getString("id"))) result.add(file)
            }
            cursor = page.optString("nextPageToken")
            check(result.size <= 5000 && cursor.length <= 4096)
        } while (cursor.isNotEmpty())
        return result
    }

    private fun folders() = list("name='Daybook' and mimeType='$FOLDER' and 'root' in parents")
        .filter { it.getString("name") == "Daybook" && it.getString("mimeType") == FOLDER }
        .map { it.getString("id") }

    fun copies(): List<DriveCopy> = folders().flatMap { folder ->
        list("'$folder' in parents and mimeType='$JSON' and name contains 'daybook-backup'")
            .filter { row ->
                val parents = row.getJSONArray("parents")
                parents.length() == 1 && parents.getString(0) == folder &&
                    row.getString("mimeType") == JSON && namePattern.matches(row.getString("name"))
            }.map { DriveCopy(it.getString("id"), it.getString("name"),
                it.getString("version"), it.getString("modifiedTime")) }
    }.sortedByDescending { Instant.parse(it.modified) }

    private fun bytes(id: String): ByteArray =
        http.request("files/$id?alt=media", null, JSON).also { require(it.size in 1..DRIVE_LIMIT) }

    fun download(id: String, version: String): String {
        val selected = copies().singleOrNull { it.id == id && it.version == version }
            ?: throw DriveRefusal("changed")
        val text = Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes(selected.id))).toString()
        if (get("files/$id?fields=version").getString("version") != version) throw DriveRefusal("changed")
        return text
    }

    fun upload(data: ByteArray, now: Long, current: () -> Boolean) {
        require(data.size in 1..DRIVE_LIMIT)
        val journal = JSONObject(data.decodeToString())
        val entries = journal.optJSONObject("mood")?.optJSONArray("entries")?.length() ?: 0
        if (journal.optInt("schemaVersion") != 4 ||
            journal.getJSONArray("sessions").length() + journal.getJSONArray("weights").length() + entries == 0)
            throw DriveRefusal("empty")
        if (!current()) throw DriveRefusal("changed")
        val folder = folders().firstOrNull() ?: run {
            if (!current()) throw DriveRefusal("changed")
            val meta = JSONObject().put("name", "Daybook").put("mimeType", FOLDER)
            newId(http.request("files?fields=id", meta.toString().toByteArray(), JSON))
        }
        val info = get("files/$folder?fields=mimeType,ownedByMe,shared,trashed,name")
        if (!info.getBoolean("ownedByMe") || info.getBoolean("shared") || info.getBoolean("trashed") ||
            info.getString("name") != "Daybook" || info.getString("mimeType") != FOLDER) throw DriveRefusal("changed")
        val file = "daybook-backup-${stamp.format(Instant.ofEpochMilli(now))}-${UUID.randomUUID()}.json"
        val meta = JSONObject().put("name", file).put("mimeType", JSON).put("parents", JSONArray().put(folder))
        val boundary = UUID.randomUUID().toString()
        val header = "--$boundary\r\nContent-Type: $JSON; charset=UTF-8\r\n\r\n$meta\r\n" +
            "--$boundary\r\nContent-Type: $JSON\r\n\r\n"
        val multipart = header.toByteArray() + data + "\r\n--$boundary--\r\n".toByteArray()
        if (!current()) throw DriveRefusal("changed")
        val id = newId(http.request("upload/files?uploadType=multipart&fields=id", multipart,
            "multipart/related; boundary=$boundary"))
        if (!bytes(id).contentEquals(data)) throw DriveRefusal("verify")
    }
}
