package com.streamplay.app.ui

import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PlayCircle
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.TravelExplore
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.streamplay.app.R
import com.streamplay.app.stream.StreamRequest
import com.streamplay.app.ui.player.VideoPlayerActivity
import com.streamplay.app.ui.screens.SettingsScreen
import com.streamplay.app.ui.screens.StreamUrlScreen
import com.streamplay.app.ui.screens.WebCatcherScreen
import com.streamplay.app.ui.theme.Brand
import com.streamplay.app.ui.theme.StreamPlayTheme
import com.streamplay.app.ui.theme.isDarkTheme

private enum class MainTab(val label: String, val icon: ImageVector) {
    STREAM("Stream", Icons.Rounded.PlayCircle),
    WEB("Web Catcher", Icons.Rounded.TravelExplore),
    SETTINGS("Settings", Icons.Rounded.Settings)
}

class MainActivity : ComponentActivity() {

    private val viewModel: MainViewModel by viewModels()
    private var pendingUrlInput by mutableStateOf("")

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        if (savedInstanceState == null) {
            handleIncomingIntent(intent)
        }

        setContent {
            val themeMode by viewModel.themeMode.collectAsStateWithLifecycle()
            val dark = isDarkTheme(themeMode)
            DisposableEffect(dark) {
                enableEdgeToEdge(
                    statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { dark },
                    navigationBarStyle = SystemBarStyle.auto(LIGHT_SCRIM, DARK_SCRIM) { dark }
                )
                onDispose {}
            }

            StreamPlayTheme(themeMode) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    AppShell(
                        viewModel = viewModel,
                        urlInput = pendingUrlInput,
                        onUrlChange = { pendingUrlInput = it },
                        onLaunchPlayer = { request, startPos ->
                            startActivity(VideoPlayerActivity.createIntent(this, request, startPos))
                        }
                    )
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent)
    }

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT)
                val extracted = viewModel.extractFirstHttpUrl(sharedText) ?: return
                pendingUrlInput = extracted
                startActivity(VideoPlayerActivity.createIntent(this, StreamRequest(url = extracted)))
            }
            Intent.ACTION_VIEW -> {
                val data: Uri = intent.data ?: return
                val urlStr = data.toString()
                if (urlStr.startsWith("http://", ignoreCase = true) ||
                    urlStr.startsWith("https://", ignoreCase = true)
                ) {
                    pendingUrlInput = urlStr
                }
                startActivity(VideoPlayerActivity.createIntent(this, StreamRequest(url = urlStr)))
            }
        }
    }

    private companion object {
        val LIGHT_SCRIM = Color.argb(0xe6, 0xFF, 0xFF, 0xFF)
        val DARK_SCRIM = Color.argb(0x80, 0x1B, 0x1B, 0x1B)
    }
}

@Composable
private fun AppShell(
    viewModel: MainViewModel,
    urlInput: String,
    onUrlChange: (String) -> Unit,
    onLaunchPlayer: (StreamRequest, Long) -> Unit
) {
    val context = LocalContext.current
    val recentStreams by viewModel.recentStreams.collectAsStateWithLifecycle()
    val themeMode by viewModel.themeMode.collectAsStateWithLifecycle()
    val cacheBytes by viewModel.cacheBytes.collectAsStateWithLifecycle()

    var currentTab by rememberSaveable { mutableStateOf(MainTab.STREAM) }
    BackHandler(enabled = currentTab != MainTab.STREAM) { currentTab = MainTab.STREAM }

    val localVideoPicker = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        onLaunchPlayer(StreamRequest(url = uri.toString(), title = uri.lastPathSegment ?: "Local Video"), 0L)
    }

    // A soft glow in the logo's colours behind the top of every screen.
    val glowTop = Brand.Violet.copy(alpha = 0.20f)
    val glowSide = Brand.Coral.copy(alpha = 0.14f)
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .drawBehind {
                drawRect(
                    Brush.radialGradient(
                        listOf(glowTop, glowTop.copy(alpha = 0f)),
                        center = Offset(size.width * 0.9f, 0f),
                        radius = size.width * 0.9f
                    )
                )
                drawRect(
                    Brush.radialGradient(
                        listOf(glowSide, glowSide.copy(alpha = 0f)),
                        center = Offset(0f, size.height * 0.12f),
                        radius = size.width * 0.7f
                    )
                )
            }
    ) {
        val useRail = maxWidth >= 600.dp

        Row(modifier = Modifier.fillMaxSize()) {
            if (useRail) {
                NavigationRail(
                    containerColor = MaterialTheme.colorScheme.surfaceContainer,
                    modifier = Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Vertical + WindowInsetsSides.Start))
                ) {
                    MainTab.entries.forEach { tab ->
                        NavigationRailItem(
                            selected = currentTab == tab,
                            onClick = { currentTab = tab },
                            icon = { Icon(tab.icon, contentDescription = tab.label) },
                            label = { Text(tab.label) }
                        )
                    }
                }
            }

            Scaffold(
                containerColor = androidx.compose.ui.graphics.Color.Transparent,
                topBar = { BrandBar() },
                bottomBar = {
                    if (!useRail) {
                        NavigationBar(containerColor = MaterialTheme.colorScheme.surfaceContainer) {
                            MainTab.entries.forEach { tab ->
                                NavigationBarItem(
                                    selected = currentTab == tab,
                                    onClick = { currentTab = tab },
                                    icon = { Icon(tab.icon, contentDescription = tab.label) },
                                    label = { Text(tab.label) }
                                )
                            }
                        }
                    }
                }
            ) { innerPadding ->
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(innerPadding)
                        .consumeWindowInsets(innerPadding)
                ) {
                    when (currentTab) {
                        MainTab.STREAM -> StreamUrlScreen(
                            urlInput = urlInput,
                            onUrlChange = onUrlChange,
                            recentStreams = recentStreams,
                            onStreamRequest = onLaunchPlayer,
                            onPickLocalVideo = { localVideoPicker.launch(arrayOf("video/*", "*/*")) },
                            onRemoveRecent = viewModel::removeRecentStream,
                            onExtractUrlFromText = viewModel::extractFirstHttpUrl
                        )
                        MainTab.WEB -> WebCatcherScreen(
                            onStreamRequest = { req -> onLaunchPlayer(req, 0L) }
                        )
                        MainTab.SETTINGS -> SettingsScreen(
                            themeMode = themeMode,
                            cacheBytes = cacheBytes,
                            onSetThemeMode = viewModel::setThemeMode,
                            onRefreshCacheSize = viewModel::refreshCacheSize,
                            onClearCache = viewModel::clearStreamCache,
                            onClearHistory = viewModel::clearHistory
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun BrandBar() {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Image(
            painter = painterResource(id = R.drawable.ic_streamplay_logo),
            contentDescription = null,
            modifier = Modifier.size(34.dp)
        )
        Text(
            text = buildAnnotatedString {
                append("Stream")
                withStyle(SpanStyle(brush = Brand.gradient)) { append("Play") }
            },
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.ExtraBold
        )
    }
}
