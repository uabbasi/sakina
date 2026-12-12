package org.myfastingapp.app.backup

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

// What the home server's receiver (server/daybook_backup.py) says, as the app reads it. The shapes come from
// docs/FAMILY_PLAN.md, "Rules the receiver follows"; everything the app assumes about the wire is in this file.

/** `GET /v1/backups`: every install under this Tailscale login, each with its newest copies first. */
@Serializable
data class BackupListing(
    val login: String = "",
    val installs: List<InstallBackups> = emptyList(),
)

@Serializable
data class InstallBackups(
    val id: String,
    /** When the install first uploaded: a "YYYY-MM-DD…" string or epoch millis. */
    val first: JsonPrimitive? = null,
    val backups: List<BackupCopy> = emptyList(),
) {
    /** The newest copy with any entries; the receiver refuses empty uploads, but a hand-copied file may be empty. */
    val newestWithData: BackupCopy? get() = backups.firstOrNull { it.entries > 0 }

    fun firstDate(zone: ZoneId): LocalDate? =
        first?.longOrNull?.let { Instant.ofEpochMilli(it).atZone(zone).toLocalDate() }
            ?: first?.contentOrNull?.let(::nameDate)
            ?: backups.lastOrNull()?.let { nameDate(it.name) }
}

@Serializable
data class BackupCopy(
    /** `YYYY-MM-DD`, or `YYYY-MM-DD-HHMMSS` for an earlier copy kept that day. */
    val name: String,
    val savedAt: Long = 0,
    val bytes: Long = 0,
    val sessions: Int = 0,
    val weights: Int = 0,
    /** Schema 4; an older receiver doesn't send it. */
    val moodEntries: Int = 0,
    /** Mood definitions, so a file of the owner's activities alone says what it holds; older receivers send neither. */
    val activities: Int = 0,
    val groups: Int = 0,
    val platform: String? = null,
    val device: String? = null,
    val appVersion: String? = null,
) {
    val entries: Int get() = sessions + weights + moodEntries
}

/** What one `PUT /v1/backup` came to, from the responses table in "Rules the app follows". */
sealed interface UploadResult {
    /** 200. [login] is the Tailscale login the server saw, when it says. */
    data class Saved(val login: String?) : UploadResult

    /** 409 `wrong_login`: this install's folder belongs to another login. */
    data class WrongLogin(val boundTo: String, val login: String) : UploadResult

    /** 403 `not_enrolled`: the login has no folder on the server. */
    data class NotEnrolled(val login: String) : UploadResult

    /** 5xx, including 507 when the server's disk is full. */
    data class ServerProblem(val code: Int) : UploadResult

    /** No connection, or a timeout. */
    data object Unreachable : UploadResult

    /** Anything else (400, 411, 413, 422...): a bug on one side. */
    data class Refused(val code: Int, val error: String) : UploadResult
}

fun uploadResult(code: Int, body: String?): UploadResult {
    val fields = runCatching { Json.parseToJsonElement(body.orEmpty()).jsonObject }.getOrNull()
    fun field(name: String) = fields?.get(name)?.let { runCatching { it.jsonPrimitive.contentOrNull }.getOrNull() }
    val error = field("error").orEmpty()
    return when {
        code == 200 -> UploadResult.Saved(field("login"))
        code == 409 && error == "wrong_login" -> UploadResult.WrongLogin(field("boundTo").orEmpty(), field("login").orEmpty())
        code == 403 -> UploadResult.NotEnrolled(field("login").orEmpty())
        code >= 500 -> UploadResult.ServerProblem(code)
        else -> UploadResult.Refused(code, error)
    }
}

fun parseListing(body: String): BackupListing {
    val listing = listingJson.decodeFromString(BackupListing.serializer(), body)
    // Only what the app can safely put back into a URL: a UUID install and a dated copy name.
    return listing.copy(
        installs = listing.installs
            .filter { INSTALL_ID.matches(it.id) }
            .map { install -> install.copy(backups = install.backups.filter { COPY_NAME.matches(it.name) }) },
    )
}

/** The date a copy was made, from its name. */
fun nameDate(name: String): LocalDate? = runCatching { LocalDate.parse(name.take(10)) }.getOrNull()

internal val INSTALL_ID = Regex("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
internal val COPY_NAME = Regex("\\d{4}-\\d{2}-\\d{2}(-\\d{6})?")

private val listingJson = Json {
    ignoreUnknownKeys = true
    coerceInputValues = true
}
