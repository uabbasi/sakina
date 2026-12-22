package io.abbasi.sakina.rune

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.nio.ByteBuffer
import org.json.JSONArray
import org.json.JSONObject

private const val READ = Intent.FLAG_GRANT_READ_URI_PERMISSION
private const val NOTE_LIMIT = 256_000
private val excluded = setOf("node_modules", "vendor", "build", "dist", "deriveddata", "__pycache__",
    "generated", "ai", "wiki", "archive", "archives", "trash", "cache", "templates", "private")

/** Keep the URI in the Android sandbox. Only a generation number crosses JNI. */
internal object PhoneTree {
    lateinit var app: Context
    private val prefs get() = app.getSharedPreferences("rune_read_tree", Context.MODE_PRIVATE)
    private val tree get() = prefs.getString("uri", null)?.let(Uri::parse)
    private val resolver get() = app.contentResolver
    @Volatile var pending = false
    @Volatile private var failed = false

    private fun readable(uri: Uri) =
        resolver.persistedUriPermissions.any { it.uri == uri && it.isReadPermission }

    private fun release(uri: Uri?) {
        if (uri != null) resolver.releasePersistableUriPermission(uri, READ)
    }

    @Synchronized fun select(uri: Uri?) {
        val old = tree
        val owned = prefs.getBoolean("owned", false)
        // Never release a pre-existing grant from another feature or legacy install.
        val acquired = uri != null && !readable(uri)
        if (uri != null) {
            require(uri.scheme == "content" && DocumentsContract.isTreeUri(uri))
            if (acquired) resolver.takePersistableUriPermission(uri, READ)
        }
        try {
            if (uri != null) check(readable(uri))
            check(prefs.edit().putString("uri", uri?.toString())
                .putBoolean("owned", acquired || (old == uri && owned))
                .putLong("generation", prefs.getLong("generation", 0) + 1).commit())
        } catch (e: Exception) {
            if (acquired) release(uri)
            throw e
        }
        failed = false
        if (owned && old != uri && old != null && readable(old)) release(old)
    }

    @Synchronized fun complete(uri: Uri?, denied: Boolean) {
        if (!pending) return
        try {
            if (denied) failed = true
            else if (uri != null) select(uri)
        } catch (_: Exception) { failed = true }
        finally { pending = false }
    }

    // Positive = the current persisted grant. 0 = disconnected, -1 = picker
    // open, -2 = revoked or denied, -4 = Android bridge unavailable.
    @Synchronized fun command(action: Int, activity: Activity?): Long {
        try {
            when (action) {
                1 -> if (!pending) {
                    if (activity == null) return -4
                    pending = true
                    activity.runOnUiThread {
                        try {
                            check(!activity.isFinishing && !activity.isDestroyed)
                            activity.startActivity(Intent(activity, FolderPickerActivity::class.java))
                        } catch (_: Exception) { complete(null, true) }
                    }
                }
                2 -> {
                    pending = false
                    select(null)
                }
            }
            if (pending) return -1
            if (failed) return -2
            val uri = tree ?: return 0
            if (!readable(uri)) return -2
            return prefs.getLong("generation", 0)
        } catch (_: Exception) { return -4 }
    }

    fun read(grant: Long): String? {
        if (grant <= 0 || command(0, null) != grant) return null
        val uri = tree ?: return null
        return readTree(Provider(app, uri), DocumentsContract.getTreeDocumentId(uri)) {
            command(0, null) == grant
        }
    }
}

@Suppress("DEPRECATION")
class FolderPickerActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (!PhoneTree.pending) finish()
        else if (savedInstanceState == null) {
            try {
                startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                    .addFlags(READ or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION), 1)
            } catch (_: Exception) {
                PhoneTree.complete(null, true)
                finish()
            }
        }
    }
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val uri = data?.data?.takeIf { resultCode == RESULT_OK && data.flags and READ != 0 }
        PhoneTree.complete(uri, resultCode == RESULT_OK && uri == null)
        finish()
    }
}

internal data class Entry(val id: String, val name: String, val folder: Boolean, val modified: Long)
internal interface TreeSource {
    fun children(id: String, visit: (Entry) -> Boolean)
    fun bytes(id: String): ByteArray?
}

private class Provider(context: Context, private val tree: Uri) : TreeSource {
    private val resolver = context.contentResolver
    override fun children(id: String, visit: (Entry) -> Boolean) {
        val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val cols = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE, Document.COLUMN_LAST_MODIFIED)
        checkNotNull(resolver.query(uri, cols, null, null, null)).use { rows ->
            while (rows.moveToNext()) {
                val item = Entry(rows.getString(0), rows.getString(1) ?: "", rows.getString(2) ==
                    Document.MIME_TYPE_DIR, rows.getLong(3))
                if (!visit(item)) return
            }
        }
    }
    override fun bytes(id: String): ByteArray? =
        resolver.openInputStream(DocumentsContract.buildDocumentUriUsingTree(tree, id))
            ?.use { it.readNBytes(NOTE_LIMIT + 1) }
}

internal fun readTree(provider: TreeSource, root: String, current: () -> Boolean): String? {
    try {
        val folders = ArrayDeque<Pair<String, String>>()
        folders.add(root to "")
        val seen = mutableSetOf(root)
        val files = mutableListOf<Entry>()
        var limited = false
        var remaining = 8192
        var directories = 1
        while (folders.isNotEmpty() && !limited) {
            if (!current()) return null
            val (parent, path) = folders.removeFirst()
            provider.children(parent) { row ->
                val name = row.name
                if (--remaining < 0) {
                    limited = true
                    return@children false
                }
                if (name.isBlank() || name.startsWith('.') || name.any { it.isISOControl() || it in "/\\" } ||
                    path.length + name.length > 1024 || !seen.add(row.id)) return@children true
                if (row.folder) {
                    if (name.lowercase() !in excluded) {
                        if (++directories > 500) limited = true
                        else folders.add(row.id to "$path$name/")
                    }
                } else if (name.endsWith(".md", true) && !name.equals("Sakina Tasks.md", true) &&
                    !name.startsWith("Sakina Coach - ", true)) {
                    if (files.size == 500) limited = true
                    else files.add(row.copy(name = path + name))
                }
                !limited
            }
        }
        var budget = 16 * 1024 * 1024
        var skipped = 0
        val notes = JSONArray()
        for (file in files.sortedBy { it.name }) {
            if (!current()) return null
            if (budget < NOTE_LIMIT + 1) {
                limited = true
                break
            }
            try {
                val bytes = checkNotNull(provider.bytes(file.id))
                require(bytes.size <= NOTE_LIMIT)
                val body = Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString()
                notes.put(JSONObject().put("path", "Phone folder/" + file.name)
                    .put("body", body).put("modified", file.modified))
                budget -= bytes.size
            } catch (e: SecurityException) { return null }
            catch (_: Exception) {
                skipped++
                budget -= NOTE_LIMIT + 1
            }
        }
        if (!current()) return null
        return JSONObject().put("notes", notes).put("limited", limited).put("skipped", skipped).toString()
    } catch (_: Exception) { return null }
}
