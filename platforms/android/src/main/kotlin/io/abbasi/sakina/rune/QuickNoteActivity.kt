package io.abbasi.sakina.rune

import android.app.Activity
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.speech.RecognizerIntent
import android.view.WindowManager
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.RemoteViews
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.io.FileOutputStream
import java.util.UUID

class QuickNoteWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val views = RemoteViews(context.packageName, R.layout.quick_note)
        for (button in listOf(R.id.quick_write, R.id.quick_dictate)) {
            val launch = Intent(context, QuickNoteActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra("dictate", button == R.id.quick_dictate)
            views.setOnClickPendingIntent(button, PendingIntent.getActivity(context, button, launch,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
        }
        manager.updateAppWidget(ids, views)
    }
}

// A separate task keeps an unfinished Rune editor intact. No audio or note text in the widget.
class QuickNoteActivity : Activity() {
    private lateinit var body: EditText
    private var showHint = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        // A stray tap beside the dialog must not throw the note away.
        setFinishOnTouchOutside(false)
        body = EditText(this).apply {
            id = android.R.id.edit
            hint = "Write a quick note…"
            minLines = 3
            maxLines = 8
            minWidth = (260 * resources.displayMetrics.density).toInt()
            isSaveEnabled = true
        }
        val preferences = getPreferences(MODE_PRIVATE)
        val hints = preferences.getInt("voice_hints", 0)
        showHint = savedInstanceState?.getBoolean("showHint") ?: (hints < 3)
        if (savedInstanceState == null && showHint) {
            preferences.edit().putInt("voice_hints", hints + 1).apply()
        }
        val controls = LinearLayout(this).apply {
            addView(Button(context).apply {
                text = "🎤 Speak"
                setOnClickListener { dictate() }
            })
            addView(Button(context).apply {
                text = "Cancel"
                setOnClickListener { finish() }
            })
        }
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(24, 24, 24, 24)
            addView(body)
            if (showHint) addView(TextView(context).apply { text = "Press 🎤 to speak" })
            addView(controls)
            addView(Button(context).apply {
                text = "Save to inbox"
                setOnClickListener { save() }
            })
        })
        body.requestFocus()
        if (savedInstanceState == null && intent.getBooleanExtra("dictate", false)) {
            dictate()
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean("showHint", showHint)
    }

    private fun dictate() {
        try {
            startActivityForResult(Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true), 1)
        } catch (_: ActivityNotFoundException) {
            body.error = "Dictation unavailable. Type here instead."
        }
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        super.onActivityResult(request, result, data)
        if (request == 1 && result == RESULT_OK) {
            data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.let {
                if (body.text.lastOrNull()?.isWhitespace() == false) body.append(" ")
                body.append(it)
            }
        }
    }

    private fun save() {
        val text = body.text.toString()
        if (text.isBlank()) { body.error = "Write something first."; return }
        val bytes = text.toByteArray()
        if (bytes.size > 65536 || '\u0000' in text) { body.error = "Use a shorter plain text note."; return }
        val inbox = File(timerRoot(), "QuickNotes")
        val temporary = File(inbox, ".${UUID.randomUUID()}")
        try {
            inbox.mkdirs()
            FileOutputStream(temporary).use { it.write(bytes); it.fd.sync() }
            if (!temporary.renameTo(File(inbox, "${temporary.name.drop(1)}.md"))) throw java.io.IOException()
        } catch (_: java.io.IOException) {
            temporary.delete()
            body.error = "Couldn’t save. Check available space and try again."
            return
        }
        Toast.makeText(this, "Saved on this phone. Find it in Sakina → Notes.", Toast.LENGTH_LONG).show()
        finish()
    }
}
