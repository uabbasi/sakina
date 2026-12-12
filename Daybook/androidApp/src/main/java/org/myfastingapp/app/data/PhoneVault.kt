package org.myfastingapp.app.data

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext

internal data class VaultNote(val uri: Uri, val title: String)
internal data class VaultListing(val files: List<VaultNote>, val limited: Boolean)
private val folderKey = stringPreferencesKey("vault_folder")
private const val noteLimit = 256_000
private val excluded = setOf("node_modules", "vendor", "build", "dist", "deriveddata", "__pycache__", "generated", "ai", "wiki", "archive", "archives", "trash", "cache", "templates", "private")

internal class PhoneVault(private val context: Context) {
    private val resolver = context.contentResolver
    val folder = context.sources.data.map { it[folderKey]?.let(Uri::parse) }
    private val grants = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    suspend fun choose(tree: Uri?) {
        val previous = folder.first()
        if (tree != null) {
            try { resolver.takePersistableUriPermission(tree, grants) }
            catch (_: SecurityException) { resolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
        context.sources.edit { prefs ->
            // Preserve the old grant until the new selection has been stored.
            if (tree != null) prefs[folderKey] = tree.toString() else prefs.remove(folderKey)
        }
        if (previous != null && previous != tree) {
            resolver.persistedUriPermissions.firstOrNull { it.uri == previous }?.let {
                val flags = (if (it.isReadPermission) Intent.FLAG_GRANT_READ_URI_PERMISSION else 0) or
                    (if (it.isWritePermission) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else 0)
                runCatching { resolver.releasePersistableUriPermission(previous, flags) }
            }
        }
    }

    fun canWrite(tree: Uri) = resolver.persistedUriPermissions.any { it.uri == tree && it.isWritePermission }

    suspend fun list(tree: Uri): VaultListing = withContext(Dispatchers.IO) {
        val folders = ArrayDeque<Pair<String, String>>()
        folders.add(DocumentsContract.getTreeDocumentId(tree) to "")
        val seen = mutableSetOf<String>()
        val files = mutableListOf<VaultNote>()
        while (folders.isNotEmpty() && seen.size < 500 && files.size < 500) {
            val (parent, path) = folders.removeFirst()
            if (!seen.add(parent)) continue
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parent)
            val cols = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
            val cursor = resolver.query(children, cols, null, null, null) ?: error("Couldn't read this folder.")
            cursor.use { data ->
                while (data.moveToNext()) {
                    val name = data.getString(1) ?: continue
                    if (name.startsWith('.') || '/' in name || '\u0000' in name) continue
                    val id = data.getString(0)
                    if (data.getString(2) == Document.MIME_TYPE_DIR) {
                        if (name.lowercase() !in excluded) folders.add(id to "$path$name/")
                    } else if (name.endsWith(".md", true)) {
                        if (files.size >= 500) return@withContext VaultListing(files.sortedBy { it.title }, true)
                        files.add(VaultNote(DocumentsContract.buildDocumentUriUsingTree(tree, id), path + name))
                    }
                }
            }
        }
        VaultListing(files.sortedBy { it.title }, folders.isNotEmpty())
    }

    suspend fun read(file: VaultNote): PhoneNote = withContext(Dispatchers.IO) {
        val bytes = resolver.openInputStream(file.uri)?.use { it.readNBytes(noteLimit + 1) } ?: error("Couldn't read the note.")
        require(bytes.size <= noteLimit) { "Choose a Markdown note under 256 KB." }
        PhoneNote(file.uri.toString(), file.title, Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString())
    }

    suspend fun create(tree: Uri, title: String, body: String) = withContext(Dispatchers.IO) {
        val name = title.trim().removeSuffix(".md")
        require(name.isNotBlank() && !name.startsWith('.') && name.length <= 120 &&
            name.none { it.isISOControl() || it in "/\\" } && body.isNotBlank() && body.toByteArray().size <= noteLimit) { "Enter a title and note under 256 KB." }
        val parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        val destination = DocumentsContract.createDocument(resolver, parent, "text/markdown", "$name.md") ?: error("Couldn't create the note.")
        try {
            checkNotNull(resolver.openOutputStream(destination)).use { it.write(body.toByteArray()) }
        } catch (e: Exception) {
            runCatching { DocumentsContract.deleteDocument(resolver, destination) }
            throw e
        }
    }
}
