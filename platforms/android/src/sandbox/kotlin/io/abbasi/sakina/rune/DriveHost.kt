package io.abbasi.sakina.rune

import android.app.Activity

// The sandbox has no Google sign-in, Drive network client or background work.
class DriveConsentActivity : Activity()

@Suppress("UNUSED_PARAMETER")
internal object DriveHost {
    fun start(activity: Activity?, id: String, request: String, bytes: ByteArray?) = false
    fun poll(id: String): String? = null
    fun cancel(id: String) {}
}
