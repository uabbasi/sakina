package org.myfastingapp.app.backup

import java.io.File
import java.util.UUID

/**
 * This install's random ID, in a file phone backups and phone-to-phone transfers skip (on Android the app's
 * noBackupFilesDir). No file, or one that isn't a UUID, means a new install, so a new ID. Uploads read it from
 * the file every time and never from a copy kept elsewhere.
 */
object InstallId {
    private const val FILE_NAME = "install-id"

    @Synchronized
    fun read(dir: File): String =
        runCatching { File(dir, FILE_NAME).readText().trim() }.getOrNull()?.takeIf { INSTALL_ID.matches(it) }
            ?: renew(dir)

    /** Starts a new install with a fresh ID. */
    @Synchronized
    fun renew(dir: File): String {
        val id = UUID.randomUUID().toString()
        dir.mkdirs()
        val tmp = File(dir, "$FILE_NAME.tmp")
        tmp.writeText(id)
        check(tmp.renameTo(File(dir, FILE_NAME))) { "Could not save this install's ID." }
        return id
    }
}
