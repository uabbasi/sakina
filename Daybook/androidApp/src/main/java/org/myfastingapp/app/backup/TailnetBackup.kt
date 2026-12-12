package org.myfastingapp.app.backup

import org.myfastingapp.app.domain.UserStateError
import org.myfastingapp.app.domain.userCheck
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * The configured home server over Tailscale. A debug build can also use a
 * local receiver for tests. [sandbox] uploads go to the server's sandbox/ folder, which is never listed.
 * [testLogin] stands in for the header `tailscale serve` adds, for that local receiver only.
 */
class TailnetBackup(
    private val baseUrl: String,
    private val sandbox: Boolean = false,
    private val testLogin: String? = null,
) {
    /** `PUT /v1/backup`: one full snapshot, filed under [installId]. */
    fun upload(installId: String, json: String): UploadResult = try {
        val (code, body) = request("PUT", "/v1/backup" + if (sandbox) "?sandbox=1" else "", installId, json.toByteArray())
        uploadResult(code, body)
    } catch (e: IOException) {
        UploadResult.Unreachable
    }

    /** `GET /v1/backups`. Without a listing it throws with the line to show; a 403 names the login that isn't set up. */
    fun list(): BackupListing {
        val (code, body) = try {
            request("GET", "/v1/backups")
        } catch (e: IOException) {
            throw UserStateError("Can't reach the home server.")
        }
        // The same replies as an upload's.
        return when (val reply = uploadResult(code, body)) {
            is UploadResult.Saved -> runCatching { parseListing(body.orEmpty()) }.getOrElse { throw UserStateError(SERVER_PROBLEM) }
            is UploadResult.NotEnrolled -> throw UserStateError(notEnrolled(reply.login))
            else -> throw UserStateError(SERVER_PROBLEM)
        }
    }

    /** `GET /v1/backup/<install>/<name>`: one copy's JSON. */
    fun download(install: String, name: String): String {
        require(INSTALL_ID.matches(install) && COPY_NAME.matches(name)) { "Not a backup copy: $install/$name" }
        val (code, body) = try {
            request("GET", "/v1/backup/$install/$name")
        } catch (e: IOException) {
            throw UserStateError("Can't reach the home server.")
        }
        userCheck(code == 200 && body != null) { "The home server couldn't send that copy. Try again later." }
        return body
    }

    /**
     * `POST /v1/archive/<install>`: once a file from elsewhere has been brought back, the server moves its folder out of
     * the listing (never deleting it). The HTTP status; the server refuses a phone's install, and any sandbox caller.
     */
    fun archive(install: String): Int {
        require(INSTALL_ID.matches(install)) { "Not an install: $install" }
        return request("POST", "/v1/archive/$install" + if (sandbox) "?sandbox=1" else "", body = ByteArray(0)).first
    }

    private fun request(method: String, path: String, installId: String? = null, body: ByteArray? = null): Pair<Int, String?> {
        if (baseUrl.isBlank()) throw IOException("No home backup server configured")
        val connection = URL(baseUrl.trimEnd('/') + path).openConnection() as HttpURLConnection
        try {
            connection.requestMethod = method
            connection.connectTimeout = 10_000
            connection.readTimeout = 30_000
            connection.useCaches = false
            installId?.let { connection.setRequestProperty("X-Daybook-Install", it) }
            testLogin?.let { connection.setRequestProperty("Tailscale-User-Login", it) }
            if (body != null) {
                connection.doOutput = true
                connection.setFixedLengthStreamingMode(body.size)
                connection.setRequestProperty("Content-Type", "application/json")
                connection.outputStream.use { it.write(body) }
            }
            val code = connection.responseCode
            val text = (if (code < 400) connection.inputStream else connection.errorStream)
                ?.bufferedReader()?.use { it.readText() }
            return code to text
        } finally {
            connection.disconnect()
        }
    }

}
