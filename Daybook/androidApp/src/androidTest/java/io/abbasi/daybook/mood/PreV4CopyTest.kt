package io.abbasi.daybook.mood

import android.content.Context
import android.database.sqlite.SQLiteDatabase
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.abbasi.daybook.copyBeforeV4
import java.io.File
import kotlinx.datetime.LocalDate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/** The dated copy before v4 (MOOD_SPEC §4.2): a row still in the WAL survives it. */
@RunWith(AndroidJUnit4::class)
class PreV4CopyTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private lateinit var dir: File
    private lateinit var dbFile: File
    private val today = LocalDate(2026, 10, 14)

    @Before
    fun setUp() {
        dir = File(context.cacheDir, "pre-v4-test").apply { deleteRecursively(); mkdirs() }
        dbFile = File(dir, "myfastingapp.db")
    }

    @After
    fun tearDown() {
        dir.deleteRecursively()
    }

    /** A v3-shaped database whose table and version are checkpointed into the main file and whose one row is only in the WAL. */
    private fun v3WithARowInTheWal(): SQLiteDatabase {
        val db = SQLiteDatabase.openDatabase(
            dbFile.path, null, SQLiteDatabase.CREATE_IF_NECESSARY or SQLiteDatabase.ENABLE_WRITE_AHEAD_LOGGING,
        )
        db.execSQL("CREATE TABLE weight_entries (id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, weightKg REAL NOT NULL)")
        db.version = 3
        db.rawQuery("PRAGMA wal_checkpoint(TRUNCATE)", null).use { it.moveToFirst() }
        db.execSQL("INSERT INTO weight_entries (weightKg) VALUES (78.2)")
        return db // left open: closing the last connection would checkpoint the row into the main file
    }

    private fun weighIns(file: File): Int =
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { db ->
            db.rawQuery("SELECT COUNT(*) FROM weight_entries WHERE weightKg = 78.2", null).use { it.moveToFirst(); it.getInt(0) }
        }

    @Test
    fun aRowStillInTheWalIsInTheCopy() {
        val open = v3WithARowInTheWal()
        try {
            assertTrue(File(dir, "myfastingapp.db-wal").length() > 0)

            val written = copyBeforeV4(dbFile, today)

            assertEquals(
                listOf("myfastingapp-pre-v4-2026-10-14.db-wal", "myfastingapp-pre-v4-2026-10-14.db-shm", "myfastingapp-pre-v4-2026-10-14.db"),
                written.map { it.name },
            )
            // The main file alone doesn't have the row, so the WAL is what carried it.
            val mainOnly = File(dir, "main-only.db")
            dbFile.copyTo(mainOnly)
            assertEquals(0, weighIns(mainOnly))
            assertEquals(1, weighIns(File(dir, "myfastingapp-pre-v4-2026-10-14.db")))
        } finally {
            open.close()
        }
        assertEquals(1, weighIns(dbFile)) // and the original is untouched
    }

    @Test
    fun theCopyIsMadeOnce() {
        v3WithARowInTheWal().close()
        assertEquals("myfastingapp-pre-v4-2026-10-14.db", copyBeforeV4(dbFile, today).last().name)
        assertEquals(emptyList<File>(), copyBeforeV4(dbFile, LocalDate(2026, 10, 15)))
        assertEquals(listOf("myfastingapp-pre-v4-2026-10-14.db"), dir.list()!!.filter { "pre-v4" in it && it.endsWith(".db") })
    }

    @Test
    fun aNewInstallOrAV4DatabaseIsNotCopied() {
        assertEquals(emptyList<File>(), copyBeforeV4(dbFile, today))
        SQLiteDatabase.openOrCreateDatabase(dbFile, null).use { it.version = 4 }
        assertEquals(emptyList<File>(), copyBeforeV4(dbFile, today))
    }

    @Test
    fun aDatabaseMadeAtV4WhoseVersionIsStillInTheWalIsNotCopied() {
        // What Room leaves on a new install until a checkpoint: the main file's header still says 0.
        val db = SQLiteDatabase.openDatabase(dbFile.path, null, SQLiteDatabase.CREATE_IF_NECESSARY or SQLiteDatabase.ENABLE_WRITE_AHEAD_LOGGING)
        try {
            db.execSQL("CREATE TABLE mood_entries (uid TEXT PRIMARY KEY NOT NULL)")
            db.version = 4
            val header = java.io.RandomAccessFile(dbFile, "r").use { if (it.length() < 100) 0 else it.run { seek(60); readInt() } }
            assertTrue("header $header", header < 4)
            assertEquals(emptyList<File>(), copyBeforeV4(dbFile, today))
        } finally {
            db.close()
        }
        assertEquals(emptyList<String>(), dir.list()!!.filter { "pre-v4" in it })
    }

    @Test
    fun aCopyCutShortIsMadeAgain() {
        v3WithARowInTheWal().close()
        File(dir, "myfastingapp-pre-v4-2026-10-13.db-wal").writeText("left by a crash")
        File(dir, "myfastingapp-pre-v4-2026-10-13.db.partial").writeText("left by a crash")
        assertEquals("myfastingapp-pre-v4-2026-10-14.db", copyBeforeV4(dbFile, today).last().name)
        assertEquals(1, weighIns(File(dir, "myfastingapp-pre-v4-2026-10-14.db")))
    }
}
