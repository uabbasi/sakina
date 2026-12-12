package org.myfastingapp.app.ui

import android.annotation.SuppressLint
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import io.abbasi.daybook.ui.StillButton
import io.abbasi.daybook.ui.StillButtonKind
import java.io.ByteArrayInputStream

private const val atlasHost = "appassets.androidplatform.net"
private val atlasTypes = mapOf(
    "FinanceAtlas.html" to "text/html", "FinanceAtlas.js" to "text/javascript",
    "workspace.js" to "text/javascript", "atlas-view.js" to "text/javascript",
    "atlas.css" to "text/css", "echarts.min.js" to "text/javascript",
)

@SuppressLint("SetJavaScriptEnabled")
@Composable
internal fun AndroidPortfolioAtlas() {
    var open by rememberSaveable { mutableStateOf(false) }
    StillButton("Explore example Portfolio Atlas", onClick = { open = true }, kind = StillButtonKind.Secondary)
    if (!open) return
    Dialog(onDismissRequest = { open = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        androidx.compose.material3.Surface(Modifier.fillMaxSize()) {
            Column {
                TextButton(onClick = { open = false }) { Text("Close Atlas · Fictional portfolio") }
                AndroidView(modifier = Modifier.fillMaxWidth().weight(1f), factory = { context ->
                    WebView(context).apply {
                        settings.javaScriptEnabled = true
                        settings.allowFileAccess = false
                        settings.allowContentAccess = false
                        settings.blockNetworkLoads = true
                        webViewClient = object : WebViewClient() {
                            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

                            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse {
                                val uri = request.url
                                val name = uri.lastPathSegment
                                val type = atlasTypes[name]
                                if (uri.scheme == "https" && uri.host == atlasHost && type != null &&
                                    uri.path == "/atlas/" + name && request.method == "GET") {
                                    return WebResourceResponse(type, "utf-8", context.assets.open("atlas/" + name))
                                }
                                return WebResourceResponse("text/plain", "utf-8", 403, "Forbidden",
                                    emptyMap(), ByteArrayInputStream(byteArrayOf()))
                            }
                        }
                        loadUrl("https://" + atlasHost + "/atlas/FinanceAtlas.html")
                    }
                }, onRelease = { it.stopLoading(); it.destroy() })
            }
        }
    }
}
