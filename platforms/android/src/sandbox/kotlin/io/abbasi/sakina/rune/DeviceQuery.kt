package io.abbasi.sakina.rune

import android.content.Context
import android.database.MatrixCursor
import android.provider.CalendarContract.Calendars

/** The emulator APK cannot read device calendar rows, even with permission. */
internal fun deviceQuery(context: Context) = CalendarQuery { uri, columns, _, _ ->
    check(context.packageName == "io.abbasi.sakina.rune.dev.sandbox")
    val cursor = MatrixCursor(columns)
    if (uri == Calendars.CONTENT_URI) cursor.addRow(arrayOf<Any?>(1L))
    else {
        val start = System.currentTimeMillis() - 60_000
        cursor.addRow(arrayOf<Any?>(42L, "Fictional workshop", start, start + 900_000, 0, 0, 0, 0, 1L))
    }
    cursor
}
