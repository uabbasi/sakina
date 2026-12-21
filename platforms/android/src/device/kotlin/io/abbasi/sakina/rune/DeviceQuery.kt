package io.abbasi.sakina.rune

import android.content.Context

internal fun deviceQuery(context: Context) = CalendarQuery { uri, columns, selection, order ->
    context.contentResolver.query(uri, columns, selection, null, order)
}
