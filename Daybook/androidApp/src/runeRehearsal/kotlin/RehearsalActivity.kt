package org.myfastingapp.app

import android.app.AlertDialog
import android.content.Intent
import android.database.sqlite.SQLiteDatabase
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.lifecycle.lifecycleScope
import dev.rune.RuneActivity
import io.abbasi.sakina.rune.timerRoot
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.exportRuneTransfer

/** Launcher for the isolated development upgrade only. Never migrate Room
 * schemas or initialize the old Application and its background jobs. */
class RehearsalActivity : ComponentActivity() {
    private val pending by lazy { File(timerRoot(), "pending-android-transfer.json") }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        check(BuildConfig.DEBUG && packageName == "io.abbasi.daybook.dev")
        if (pending.isFile || File(timerRoot(), "workspace.json").exists()) {
            openRune()
            return
        }
        AlertDialog.Builder(this)
            .setTitle("Review a Daybook copy?")
            .setMessage("Prepare a private copy of this development install for review in Rune. The original records stay in Daybook. Import only after checking the counts.")
            .setPositiveButton("Review copy") { _, _ -> stage() }
            .setNegativeButton("Cancel") { _, _ -> finish() }
            .setOnCancelListener { finish() }
            .show()
    }

    private fun stage() {
        lifecycleScope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val source = getDatabasePath("myfastingapp.db")
                    check(source.isFile)
                    SQLiteDatabase.openDatabase(source.path, null,
                        SQLiteDatabase.OPEN_READONLY or SQLiteDatabase.NO_LOCALIZED_COLLATORS
                    ).use { check(it.version == 4) }
                    val container = MyFastingAppContainer(applicationContext)
                    val json = try {
                        exportRuneTransfer(container)
                    } finally {
                        container.database.close()
                    }
                    // All writers are in this app process. Serialize publication
                    // and keep the atomic rename inside the private directory.
                    val staged = File.createTempFile("copy-", ".tmp", timerRoot())
                    try {
                        staged.outputStream().use { out ->
                            out.write(json.toByteArray())
                            out.fd.sync()
                        }
                        synchronized(application) {
                            check(!pending.exists() && !File(timerRoot(), "workspace.json").exists())
                            Files.move(staged.toPath(), pending.toPath(), StandardCopyOption.ATOMIC_MOVE)
                        }
                    } finally {
                        staged.delete()
                    }
                }
                openRune()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // Do not log error messages, file names or record contents.
                android.util.Log.w("SakinaUpgrade", "Copy failed (${e.javaClass.simpleName}) at " +
                    e.stackTrace.firstOrNull { it.className.startsWith("org.myfastingapp.") })
                AlertDialog.Builder(this@RehearsalActivity)
                    .setMessage("Could not prepare the copy. Check the original version 4 journal and try again.")
                    .setPositiveButton("Close") { _, _ -> finish() }
                    .setOnCancelListener { finish() }
                    .show()
            }
        }
    }

    private fun openRune() {
        startActivity(Intent(this, RuneActivity::class.java))
        finish()
    }
}
