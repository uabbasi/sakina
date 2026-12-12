package io.abbasi.daybook.mood.importer

import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.util.zip.ZipInputStream

/** A picked file bigger than this isn't a Daylio export (the owner's is about 2 MB); it's refused before it fills memory. */
private const val MAX_BYTES = 64 * 1024 * 1024

/**
 * One file from the picker, told apart by its contents (§5.6): a zip is a `.daylio` backup, whose `backup.daylio`
 * member is read as text (the platform's zip reader, §4.6); anything else is read as a CSV export.
 */
fun readDaylioPick(name: String, input: InputStream): PickedFile = input.buffered().use { stream ->
    stream.mark(4)
    val head = ByteArray(4)
    val n = stream.readNBytes(head, 0, 4)
    stream.reset()
    if (n == 4 && head.contentEquals(byteArrayOf(0x50, 0x4B, 0x03, 0x04))) {
        ZipInputStream(stream).use { zip ->
            val member = generateSequence { zip.nextEntry }.firstOrNull { !it.isDirectory && it.name.substringAfterLast('/') == "backup.daylio" }
            PickedFile(name, backup = member?.let { zip.readUpTo().decodeToString() } ?: "")
        }
    } else {
        PickedFile(name, csv = stream.readUpTo())
    }
}

private fun InputStream.readUpTo(): ByteArray {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (true) {
        val n = read(buffer)
        if (n < 0) return out.toByteArray()
        if (out.size() + n > MAX_BYTES) throw DaylioRefused("That file is too big to be a Daylio export.")
        out.write(buffer, 0, n)
    }
}
