package com.streamplay.app.ui.screens

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.TravelExplore
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.streamplay.app.stream.ContainerSniffer
import com.streamplay.app.stream.StreamRequest
import com.streamplay.app.ui.player.formatBytes

private data class InterceptedDownload(
    val request: StreamRequest,
    val fileName: String,
    val contentLength: Long
)

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebCatcherScreen(
    onStreamRequest: (StreamRequest) -> Unit
) {
    val context = LocalContext.current

    var addressInput by rememberSaveable { mutableStateOf("") }
    var activeUrl by rememberSaveable { mutableStateOf<String?>(null) }
    var loadProgress by remember { mutableIntStateOf(0) }
    var isLoading by remember { mutableStateOf(false) }
    var canGoBack by remember { mutableStateOf(false) }
    var canGoForward by remember { mutableStateOf(false) }
    var intercepted by remember { mutableStateOf<InterceptedDownload?>(null) }

    val webView = remember {
        WebView(context).apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.useWideViewPort = true
            settings.loadWithOverviewMode = true
            settings.userAgentString = StreamRequest.DEFAULT_USER_AGENT
            CookieManager.getInstance().setAcceptCookie(true)
            CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
        }
    }

    DisposableEffect(webView) {
        webView.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                val scheme = request?.url?.scheme?.lowercase() ?: return true
                return scheme != "http" && scheme != "https"
            }

            override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                isLoading = true
                if (!url.isNullOrBlank()) addressInput = url
                canGoBack = view?.canGoBack() == true
                canGoForward = view?.canGoForward() == true
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                isLoading = false
                if (!url.isNullOrBlank()) addressInput = url
                canGoBack = view?.canGoBack() == true
                canGoForward = view?.canGoForward() == true
            }
        }

        webView.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                loadProgress = newProgress
            }
        }

        webView.setDownloadListener { url, userAgent, contentDisposition, mimeType, contentLength ->
            if (url.isNullOrBlank()) return@setDownloadListener
            val cookies = runCatching { CookieManager.getInstance().getCookie(url) }.getOrNull()
            val referer = webView.url
            val detectedName = ContainerSniffer.parseContentDispositionFilename(contentDisposition)
                ?: runCatching { URLUtil.guessFileName(url, contentDisposition, mimeType) }.getOrNull()
                ?: "Stream Video"

            val req = StreamRequest(
                url = url,
                title = detectedName,
                userAgent = userAgent.takeIf { !it.isNullOrBlank() } ?: StreamRequest.DEFAULT_USER_AGENT,
                cookie = cookies?.takeIf { it.isNotBlank() },
                referer = referer?.takeIf { it.isNotBlank() }
            )
            intercepted = InterceptedDownload(req, detectedName, contentLength)
        }

        onDispose {
            webView.stopLoading()
            webView.destroy()
        }
    }

    fun navigateToInput() {
        val raw = addressInput.trim()
        if (raw.isEmpty()) return
        val normalized = if (raw.startsWith("http://", ignoreCase = true) ||
            raw.startsWith("https://", ignoreCase = true)
        ) raw else "https://$raw"
        addressInput = normalized
        activeUrl = normalized
        webView.loadUrl(normalized)
    }

    Column(modifier = Modifier.fillMaxSize()) {
        // Address & navigation bar
        Surface(tonalElevation = 2.dp) {
            Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 6.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(2.dp)
                ) {
                    IconButton(
                        onClick = { if (webView.canGoBack()) webView.goBack() },
                        enabled = canGoBack,
                        modifier = Modifier.size(38.dp)
                    ) {
                        Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back", modifier = Modifier.size(20.dp))
                    }
                    IconButton(
                        onClick = { if (webView.canGoForward()) webView.goForward() },
                        enabled = canGoForward,
                        modifier = Modifier.size(38.dp)
                    ) {
                        Icon(Icons.AutoMirrored.Rounded.ArrowForward, contentDescription = "Forward", modifier = Modifier.size(20.dp))
                    }
                    OutlinedTextField(
                        value = addressInput,
                        onValueChange = { addressInput = it },
                        placeholder = { Text("Enter page URL...") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                        keyboardActions = KeyboardActions(onGo = { navigateToInput() }),
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(
                        onClick = { if (activeUrl != null) webView.reload() else navigateToInput() },
                        modifier = Modifier.size(38.dp)
                    ) {
                        Icon(Icons.Rounded.Refresh, contentDescription = "Go / Reload", modifier = Modifier.size(20.dp))
                    }
                }
                if (isLoading && loadProgress in 1..99) {
                    Spacer(Modifier.height(4.dp))
                    LinearProgressIndicator(
                        progress = { loadProgress / 100f },
                        modifier = Modifier.fillMaxWidth().height(3.dp)
                    )
                }
            }
        }

        // Main web viewport or onboarding prompt
        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            if (activeUrl == null) {
                Column(
                    modifier = Modifier.fillMaxSize().padding(28.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Icon(
                        Icons.Rounded.TravelExplore,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.secondary,
                        modifier = Modifier.size(56.dp)
                    )
                    Spacer(Modifier.height(14.dp))
                    Text(
                        "Web Download Catcher",
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.Bold
                    )
                    Spacer(Modifier.height(8.dp))
                    Text(
                        "Open any page that serves MKV or MP4 download links (even behind login cookies). When you tap Download, StreamPlay captures the link + session cookies and streams it straight to the player instead of downloading.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                    Spacer(Modifier.height(16.dp))
                    Button(onClick = { navigateToInput() }, enabled = addressInput.isNotBlank()) {
                        Text("Open Page")
                    }
                }
            } else {
                AndroidView(
                    factory = { webView },
                    modifier = Modifier.fillMaxSize()
                )
            }

            // Intercepted download card at bottom
            intercepted?.let { caught ->
                Card(
                    colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
                    shape = RoundedCornerShape(18.dp),
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .padding(14.dp)
                ) {
                    Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    "Download Intercepted (Ready to Stream)",
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.primary,
                                    fontWeight = FontWeight.Bold
                                )
                                Text(
                                    text = caught.fileName,
                                    style = MaterialTheme.typography.titleSmall,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                                if (caught.contentLength > 0L) {
                                    Text(
                                        text = "Size: ${formatBytes(caught.contentLength)} • Cookies captured",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant
                                    )
                                }
                            }
                            IconButton(onClick = { intercepted = null }) {
                                Icon(Icons.Rounded.Close, contentDescription = "Dismiss")
                            }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            OutlinedButton(
                                onClick = { intercepted = null },
                                modifier = Modifier.weight(1f)
                            ) {
                                Text("Ignore")
                            }
                            Button(
                                onClick = {
                                    val req = caught.request
                                    intercepted = null
                                    onStreamRequest(req)
                                },
                                modifier = Modifier.weight(1f)
                            ) {
                                Icon(Icons.Rounded.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("Stream Instead")
                            }
                        }
                    }
                }
            }
        }
    }
}
