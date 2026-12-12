package io.abbasi.daybook

import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteException
import java.io.File
import java.io.RandomAccessFile
import kotlinx.datetime.LocalDate

/**
 * The dated copy before schema v4 (MOOD_SPEC §4.2, FAMILY_PLAN rule 9). Call it before anything opens [db] with Room.
 *
 * It copies `myfastingapp.db` together with its `-wal` and `-shm` files, whichever exist, to
 * `myfastingapp-pre-v4-YYYY-MM-DD.db` (plus `-wal` and `-shm`) beside them. The -wal file matters: Room keeps recent
 * writes there, so the main file alone can miss the latest fasts and weigh-ins. It runs once: not when there's no
 * database yet, not when a pre-v4 copy already exists, and not when the database is already at version 4 or later.
 * Returns the files it wrote.
 */
fun copyBeforeV4(db: File, today: LocalDate): List<File> {
    val dir = db.parentFile ?: return emptyList()
    val base = db.name.removeSuffix(".db")
    val alreadyCopied = dir.list()?.any { it.startsWith("$base-pre-v4-") && it.endsWith(".db") } == true
    if (!db.isFile || alreadyCopied || schemaVersion(db) >= 4) return emptyList()
    val copy = File(dir, "$base-pre-v4-$today.db")
    // The -wal and -shm first, then the main file under a temporary name renamed at the end: a copy cut short by a
    // crash has no .db file, so it is made again at the next launch.
    val sidecars = listOf("-wal", "-shm").mapNotNull { suffix ->
        File(dir, db.name + suffix).takeIf { it.isFile }?.copyTo(File(dir, copy.name + suffix), overwrite = true)
    }
    val partial = db.copyTo(File(dir, copy.name + ".partial"), overwrite = true)
    check(partial.renameTo(copy)) { "Couldn't finish $copy" }
    return sidecars + copy
}

/**
 * Room's schema version as SQLite reads it, read-only, so a version still in the -wal counts: a database Room made at
 * v4 can have 0 in its main file's header until a checkpoint. If SQLite can't open it that way, the header's.
 */
private fun schemaVersion(db: File): Int = try {
    SQLiteDatabase.openDatabase(db.path, null, SQLiteDatabase.OPEN_READONLY or SQLiteDatabase.NO_LOCALIZED_COLLATORS).use { it.version }
} catch (e: SQLiteException) {
    headerVersion(db)
}

/** SQLite's user_version (Room's schema version) from bytes 60–63 of the file header; 0 for a file too short to have one. */
private fun headerVersion(db: File): Int = RandomAccessFile(db, "r").use { f ->
    if (f.length() < 100) 0 else f.run { seek(60); readInt() }
}
