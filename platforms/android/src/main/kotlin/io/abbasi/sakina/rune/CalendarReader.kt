package io.abbasi.sakina.rune

import android.Manifest
import android.app.Activity
import android.content.ContentUris
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.database.Cursor
import android.net.Uri
import android.os.Bundle
import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Calendars
import android.provider.CalendarContract.Events
import android.provider.CalendarContract.Instances
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import org.json.JSONArray
import org.json.JSONObject

/** Only a press in the foreground Rune settings can open the system prompt. */
class CalendarPermissionActivity : Activity() {
    companion object {
        @Volatile private var pending = false
        private fun granted(context: Context) =
            context.checkSelfPermission(Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED

        internal fun status(activity: Activity?): Int = when {
            pending -> 0
            activity != null && granted(activity) -> 1
            else -> -1
        }

        internal fun request(activity: Activity?) {
            if (activity == null || pending || granted(activity)) return
            pending = true
            activity.runOnUiThread {
                if (activity.isFinishing || activity.isDestroyed) pending = false
                else activity.startActivity(Intent(activity, CalendarPermissionActivity::class.java))
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (!pending || granted(this)) finish()
        else if (savedInstanceState == null) requestPermissions(arrayOf(Manifest.permission.READ_CALENDAR), 1)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        finish()
    }

    override fun onDestroy() {
        if (!isChangingConfigurations) pending = false
        super.onDestroy()
    }
}

internal fun interface CalendarQuery {
    fun query(uri: Uri, columns: Array<String>, selection: String, order: String?): Cursor?
}

/** Android stores all-day boundaries in UTC. Read a union of both windows
 * and clip all-day occupancy back to this civil day, including DST shifts. */
internal fun readDay(
    provider: CalendarQuery,
    granted: () -> Boolean,
    zone: ZoneId = ZoneId.systemDefault(),
    date: LocalDate = LocalDate.now(zone),
): String? {
    if (!granted()) return null
    try {
        val calendars = provider.query(Calendars.CONTENT_URI, arrayOf(Calendars._ID),
            "${Calendars.VISIBLE}=1 AND ${Calendars.SYNC_EVENTS}=1", null)?.use { rows ->
            buildSet<Long> { while (rows.moveToNext()) add(rows.getLong(0)) }
        } ?: return null
        if (!granted()) return null
        if (calendars.isEmpty()) return "NO_CALENDARS"
        val start = date.atStartOfDay(zone).toInstant().toEpochMilli()
        val end = date.plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()
        val utcStart = date.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
        val utcEnd = date.plusDays(1).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
        val uri = Instances.CONTENT_URI.buildUpon()
        ContentUris.appendId(uri, minOf(start, utcStart))
        ContentUris.appendId(uri, maxOf(end, utcEnd))
        val columns = arrayOf(Instances.EVENT_ID, Instances.TITLE, Instances.BEGIN, Instances.END,
            Instances.ALL_DAY, Instances.AVAILABILITY, Instances.SELF_ATTENDEE_STATUS, Instances.STATUS, Instances.CALENDAR_ID)
        val events = JSONArray()
        provider.query(uri.build(), columns, "${Instances.VISIBLE}=1", "${Instances.BEGIN} ASC")?.use { rows ->
            while (rows.moveToNext()) {
                if (rows.getLong(8) !in calendars || rows.getInt(6) == Attendees.ATTENDEE_STATUS_DECLINED ||
                    rows.getInt(7) == Events.STATUS_CANCELED) continue
                if (rows.isNull(2) || rows.isNull(3)) return null
                val allDay = rows.getInt(4) != 0
                val from = rows.getLong(2)
                val to = rows.getLong(3)
                if (from >= (if (allDay) utcEnd else end) || to <= (if (allDay) utcStart else start)) continue
                if (to < from) return null
                events.put(JSONObject().apply {
                    put("id", "${rows.getLong(0)}@$from")
                    put("title", rows.getString(1) ?: "Untitled event")
                    put("source", "Phone calendar")
                    put("start", if (allDay) start else from)
                    put("end", if (allDay) end else to)
                    put("all_day", allDay)
                    put("busy", rows.getInt(5) != Events.AVAILABILITY_FREE)
                })
            }
        } ?: return null
        if (!granted()) return null
        return JSONObject().put("date", date.toString()).put("zone", zone.id).put("events", events).toString()
    } catch (_: RuntimeException) {
        // Denied, unavailable or interrupted provider reads never prove availability.
        return null
    }
}
