package org.myfastingapp.app

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.myfastingapp.app.backup.TailnetBackup
import org.myfastingapp.app.backup.UploadResult
import java.net.InetSocketAddress
import java.net.ServerSocket

class TailnetBackupTest {
    private val requests = mutableListOf<Seen>()
    private var reply: (HttpExchange) -> Pair<Int, String> = { 200 to """{"name":"2026-10-14","login":"first@example.test"}""" }
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
        createContext("/") { exchange ->
            val body = exchange.requestBody.readBytes().decodeToString()
            requests += Seen(
                exchange.requestMethod,
                exchange.requestURI.toString(),
                exchange.requestHeaders.getFirst("X-Daybook-Install"),
                exchange.requestHeaders.getFirst("Tailscale-User-Login"),
                exchange.requestHeaders.getFirst("Content-Length"),
                exchange.requestHeaders.getFirst("Transfer-Encoding"),
                body,
            )
            val (code, text) = reply(exchange)
            val bytes = text.toByteArray()
            exchange.sendResponseHeaders(code, bytes.size.toLong())
            exchange.responseBody.use { it.write(bytes) }
        }
        start()
    }
    private val url = "http://127.0.0.1:${server.address.port}"
    private val install = "11111111-1111-4111-8111-111111111111"

    @After
    fun stop() = server.stop(0)

    @Test
    fun uploadIsOneFixedLengthPutUnderThisInstall() {
        val json = """{"schemaVersion":3,"sessions":[],"weights":[]}"""

        val result = TailnetBackup(url).upload(install, json)

        assertEquals(UploadResult.Saved("first@example.test"), result)
        val put = requests.single()
        assertEquals("PUT", put.method)
        assertEquals("/v1/backup", put.path)
        assertEquals(install, put.install)
        assertEquals(json.length.toString(), put.length)
        assertNull(put.chunked)
        assertNull(put.login) // only tailscale serve sets it
        assertEquals(json, put.body)
    }

    @Test
    fun devBuildsUploadToTheSandboxAndCanStandInForServe() {
        TailnetBackup(url, sandbox = true, testLogin = "first@example.test").upload(install, "{}")

        assertEquals("/v1/backup?sandbox=1", requests.single().path)
        assertEquals("first@example.test", requests.single().login)
    }

    @Test
    fun archiveIsOneEmptyPostForThatInstallAndDevBuildsAskAsSandbox() {
        reply = { 200 to """{"install":"$install","moved":true}""" }

        assertEquals(200, TailnetBackup(url).archive(install))
        reply = { 403 to """{"error":"sandbox"}""" }
        assertEquals(403, TailnetBackup(url, sandbox = true).archive(install))

        val (post, dev) = requests
        assertEquals(listOf("POST", "/v1/archive/$install", "0", ""), listOf(post.method, post.path, post.length, post.body))
        assertEquals("/v1/archive/$install?sandbox=1", dev.path)
        assertEquals("Not an install: ../x", runCatching { TailnetBackup(url).archive("../x") }.exceptionOrNull()?.message)
        assertEquals(2, requests.size)
    }

    @Test
    fun errorBodiesAreRead() {
        reply = { 409 to """{"error":"wrong_login","boundTo":"second@example.test","login":"first@example.test"}""" }

        assertEquals(UploadResult.WrongLogin("second@example.test", "first@example.test"), TailnetBackup(url).upload(install, "{}"))
    }

    @Test
    fun noServerIsUnreachable() {
        val closed = ServerSocket(0).use { it.localPort }

        assertEquals(UploadResult.Unreachable, TailnetBackup("http://127.0.0.1:$closed").upload(install, "{}"))
        assertEquals("Can't reach the home server.", runCatching { TailnetBackup("http://127.0.0.1:$closed").list() }.exceptionOrNull()?.message)
    }

    @Test
    fun listingAndOneCopy() {
        reply = { exchange ->
            if (exchange.requestURI.path == "/v1/backups") {
                200 to """{"login":"first@example.test","installs":[{"id":"$install","first":"2026-10-01","backups":[{"name":"2026-10-14","sessions":2,"weights":1}]}]}"""
            } else {
                200 to """{"schemaVersion":3}"""
            }
        }
        val client = TailnetBackup(url)

        assertEquals(3, client.list().installs.single().backups.single().entries)
        assertEquals("""{"schemaVersion":3}""", client.download(install, "2026-10-14-143210"))
        assertEquals("/v1/backup/$install/2026-10-14-143210", requests.last().path)
    }

    @Test
    fun aListingFailureSaysWhy() {
        reply = { 403 to """{"error":"not_enrolled","login":"first@example.test"}""" }
        assertEquals(
            "This phone is signed in as first@example.test, which isn't set up for backup. Ask your backup administrator.",
            runCatching { TailnetBackup(url).list() }.exceptionOrNull()?.message,
        )

        reply = { 502 to "<html>bad gateway</html>" }
        assertEquals("Home server problem. Your data is safe on this phone.", runCatching { TailnetBackup(url).list() }.exceptionOrNull()?.message)
    }

    @Test(expected = IllegalArgumentException::class)
    fun downloadRefusesNamesThatArentCopies() {
        TailnetBackup(url).download(install, "../../secrets")
    }

    private data class Seen(
        val method: String,
        val path: String,
        val install: String?,
        val login: String?,
        val length: String?,
        val chunked: String?,
        val body: String,
    )
}
