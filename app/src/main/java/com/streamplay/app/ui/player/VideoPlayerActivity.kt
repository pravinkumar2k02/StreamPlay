package com.streamplay.app.ui.player

import android.app.PictureInPictureParams
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.util.Rational
import android.util.TypedValue
import android.view.View
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.OptIn
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.VolumeMute
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.AspectRatio
import androidx.compose.material.icons.rounded.Audiotrack
import androidx.compose.material.icons.rounded.BrightnessMedium
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.FastForward
import androidx.compose.material.icons.rounded.FastRewind
import androidx.compose.material.icons.rounded.Forward10
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.LockOpen
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PictureInPictureAlt
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Replay10
import androidx.compose.material.icons.rounded.RestartAlt
import androidx.compose.material.icons.rounded.ScreenRotation
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Subtitles
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.text.Cue
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.dash.DashMediaSource
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.UnrecognizedInputFormatException
import androidx.media3.ui.PlayerView
import androidx.media3.ui.SubtitleView
import com.streamplay.app.data.RecentStream
import com.streamplay.app.data.StreamRepository
import com.streamplay.app.data.SubtitleCueTransformer
import com.streamplay.app.data.SubtitleSettings
import com.streamplay.app.data.ThemeMode
import com.streamplay.app.stream.ContainerFormat
import com.streamplay.app.stream.DownloadEndpointDataSource
import com.streamplay.app.stream.DownloadEndpointSession
import com.streamplay.app.stream.LocalStreamHttpBridge
import com.streamplay.app.stream.SmartExtractorsFactory
import com.streamplay.app.stream.StreamOpenException
import com.streamplay.app.stream.StreamRequest
import com.streamplay.app.stream.StreamStats
import com.streamplay.app.ui.theme.StreamPlayTheme
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.DecoderManager
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.DecoderMode
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.FfmpegMediaSourceFactory
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.NextRenderersFactory
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.withFfmpegSubtitles
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import java.io.File
import java.util.UUID
import kotlin.math.abs
import kotlin.math.roundToInt

private enum class DragGestureAxis {
    NONE,
    HORIZONTAL_SEEK,
    VERTICAL_BRIGHTNESS,
    VERTICAL_VOLUME
}

class VideoPlayerActivity : ComponentActivity() {

    private val ioScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private lateinit var repository: StreamRepository

    private var exoPlayer: ExoPlayer? = null
    private var activeSession: DownloadEndpointSession? = null
    private var activeBridge: LocalStreamHttpBridge? = null
    private var noisyReceiver: BroadcastReceiver? = null

    private var initialBrightness: Float = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
    private var resumePositionMs: Long = 0L
    private var activeRequestUrl: String = ""
    private var activeTitle: String = "StreamPlay"
    private var activeContainerLabel: String = ContainerFormat.UNKNOWN.label

    private var currentStreamRequest by mutableStateOf<StreamRequest?>(null)
    private var isInPipMode by mutableStateOf(false)

    @OptIn(UnstableApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        )
        super.onCreate(savedInstanceState)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        initialBrightness = window.attributes.screenBrightness
        applyImmersiveSystemBars()

        repository = StreamRepository(applicationContext)

        val request = parseStreamRequest(intent)
        if (request == null || request.url.isBlank()) {
            Toast.makeText(this, "No valid stream URL provided", Toast.LENGTH_SHORT).show()
            finish()
            return
        }

        resumePositionMs = savedInstanceState?.getLong(STATE_POSITION)
            ?: intent.getLongExtra(EXTRA_START_POSITION_MS, 0L)
        currentStreamRequest = request
        activeRequestUrl = request.url
        activeTitle = request.title ?: "Connecting..."

        registerNoisyAudioReceiver()

        setContent {
            val activeReq = currentStreamRequest ?: request
            StreamPlayTheme(ThemeMode.DARK) {
                VideoPlayerScreen(
                    request = activeReq,
                    initialResumeMs = resumePositionMs,
                    inPipMode = isInPipMode,
                    onBack = { finish() },
                    onBrightnessDelta = ::adjustBrightness,
                    onToggleOrientation = ::toggleOrientation,
                    onEnterPip = ::enterPip,
                    onMetadataResolved = { title, container ->
                        activeTitle = title
                        activeContainerLabel = container.label
                        saveStreamEntry(request, title, container)
                    },
                    onOpenExternal = ::openExternalViaBridge
                )
            }
        }
    }

    private fun parseStreamRequest(intent: Intent?): StreamRequest? {
        if (intent == null) return null
        val jsonRaw = intent.getStringExtra(EXTRA_REQUEST_JSON)
        if (!jsonRaw.isNullOrBlank()) {
            runCatching { return Json.decodeFromString<StreamRequest>(jsonRaw) }
        }
        val url = intent.getStringExtra(EXTRA_URL) ?: intent.dataString ?: return null
        val title = intent.getStringExtra(EXTRA_TITLE)
        return StreamRequest(url = url, title = title)
    }

    private fun saveStreamEntry(request: StreamRequest, title: String, format: ContainerFormat) {
        if (request.url.startsWith("content://") || request.url.startsWith("file://")) return
        ioScope.launch {
            repository.saveOrUpdateStream(
                RecentStream(
                    id = UUID.nameUUIDFromBytes(request.url.toByteArray()).toString(),
                    request = request,
                    displayTitle = title,
                    containerLabel = format.label,
                    lastPlayedEpochMs = System.currentTimeMillis()
                )
            )
        }
    }

    private fun applyImmersiveSystemBars() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
    }

    private fun adjustBrightness(delta: Float) {
        val lp = window.attributes
        val current = if (lp.screenBrightness < 0f) 0.5f else lp.screenBrightness
        lp.screenBrightness = (current + delta).coerceIn(0.01f, 1.0f)
        window.attributes = lp
    }

    private fun toggleOrientation() {
        val isLandscape = resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        requestedOrientation = if (isLandscape) {
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
        } else {
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        }
    }

    private fun enterPip() {
        if (!packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            Toast.makeText(this, "Picture-in-Picture is not supported on this device", Toast.LENGTH_SHORT).show()
            return
        }
        val params = PictureInPictureParams.Builder()
            .setAspectRatio(Rational(16, 9))
            .build()
        enterPictureInPictureMode(params)
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        isInPipMode = isInPictureInPictureMode
        if (!isInPictureInPictureMode) {
            applyImmersiveSystemBars()
        }
    }

    private fun openExternalViaBridge() {
        val session = activeSession
        if (session == null) {
            val fallbackUri = Uri.parse(activeRequestUrl)
            launchExternalIntent(fallbackUri, "video/*")
            return
        }
        ioScope.launch {
            try {
                val bridge = activeBridge ?: LocalStreamHttpBridge(session).also { activeBridge = it }
                val localUrl = bridge.getStreamUrl()
                val mime = session.containerFormat.mimeType
                withContext(Dispatchers.Main) {
                    launchExternalIntent(Uri.parse(localUrl), mime)
                }
            } catch (e: Exception) {
                withContext(Dispatchers.Main) {
                    Toast.makeText(this@VideoPlayerActivity, "Could not start external bridge: ${e.message}", Toast.LENGTH_SHORT).show()
                }
            }
        }
    }

    private fun launchExternalIntent(uri: Uri, mimeType: String) {
        try {
            val viewIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, mimeType)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(Intent.createChooser(viewIntent, "Open stream with"))
        } catch (_: Exception) {
            Toast.makeText(this, "No compatible external player installed", Toast.LENGTH_SHORT).show()
        }
    }

    private fun registerNoisyAudioReceiver() {
        noisyReceiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) {
                    exoPlayer?.pause()
                }
            }
        }
        runCatching {
            ContextCompat.registerReceiver(
                this,
                noisyReceiver,
                IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
                ContextCompat.RECEIVER_NOT_EXPORTED
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        val nextReq = parseStreamRequest(intent) ?: return
        if (nextReq.url.isBlank()) return
        activeBridge?.close()
        activeBridge = null
        activeSession?.close()
        activeSession = null
        resumePositionMs = intent.getLongExtra(EXTRA_START_POSITION_MS, 0L)
        activeRequestUrl = nextReq.url
        activeTitle = nextReq.title ?: "Connecting..."
        currentStreamRequest = nextReq
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        val pos = exoPlayer?.currentPosition ?: resumePositionMs
        outState.putLong(STATE_POSITION, pos)
    }

    override fun onPause() {
        super.onPause()
        val pos = exoPlayer?.currentPosition ?: 0L
        val dur = exoPlayer?.duration?.coerceAtLeast(0L) ?: 0L
        resumePositionMs = pos
        if (!isInPipMode) {
            exoPlayer?.pause()
        }
        if (activeRequestUrl.startsWith("http")) {
            ioScope.launch {
                repository.updatePlaybackProgress(activeRequestUrl, activeTitle, activeContainerLabel, pos, dur)
            }
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        noisyReceiver?.let { runCatching { unregisterReceiver(it) } }
        val lp = window.attributes
        lp.screenBrightness = initialBrightness
        window.attributes = lp

        exoPlayer?.release()
        exoPlayer = null
        activeBridge?.close()
        activeBridge = null
        activeSession?.close()
        activeSession = null
        ioScope.cancel()
    }

    @OptIn(UnstableApi::class, ExperimentalLayoutApi::class)
    @Composable
    private fun VideoPlayerScreen(
        request: StreamRequest,
        initialResumeMs: Long,
        inPipMode: Boolean,
        onBack: () -> Unit,
        onBrightnessDelta: (Float) -> Unit,
        onToggleOrientation: () -> Unit,
        onEnterPip: () -> Unit,
        onMetadataResolved: (String, ContainerFormat) -> Unit,
        onOpenExternal: () -> Unit
    ) {
        val context = LocalContext.current
        val scope = rememberCoroutineScope()
        val audioManager = remember { context.getSystemService(Context.AUDIO_SERVICE) as AudioManager }
        val isLocalUri = remember(request.url) {
            request.url.startsWith("content://", ignoreCase = true) ||
                request.url.startsWith("file://", ignoreCase = true)
        }

        var sessionResetNonce by remember { mutableIntStateOf(0) }
        val session = remember(request, sessionResetNonce) {
            if (isLocalUri) null
            else DownloadEndpointSession(
                request = request,
                cacheDir = File(context.cacheDir, "stream_cache")
            ).also { activeSession = it }
        }

        DisposableEffect(session) {
            onDispose {
                activeBridge?.close()
                activeBridge = null
                session?.close()
                if (activeSession === session) activeSession = null
            }
        }

        val stats by (session?.stats ?: remember {
            kotlinx.coroutines.flow.MutableStateFlow(
                StreamStats(displayTitle = request.title ?: "Local Video", resolvedUrl = request.url)
            )
        }).collectAsStateWithLifecycle()

        var isInitializing by remember { mutableStateOf(!isLocalUri) }
        var isPlaying by remember { mutableStateOf(false) }
        var isBuffering by remember { mutableStateOf(true) }
        var errorMessage by remember { mutableStateOf<String?>(null) }
        var statusBanner by remember { mutableStateOf<String?>(null) }
        var reloadNonce by remember { mutableIntStateOf(0) }
        var fallbackToFfmpegExtractor by remember { mutableStateOf(false) }

        var currentPositionMs by remember { mutableLongStateOf(initialResumeMs) }
        var totalDurationMs by remember { mutableLongStateOf(0L) }
        var bufferedPositionMs by remember { mutableLongStateOf(0L) }

        var controlsVisible by remember { mutableStateOf(true) }
        var isLocked by remember { mutableStateOf(false) }
        var unlockHintVisible by remember { mutableStateOf(false) }

        var doubleTapDeltaSec by remember { mutableIntStateOf(0) }
        var doubleTapSide by remember { mutableIntStateOf(0) } // -1 left, +1 right
        var doubleTapCounter by remember { mutableIntStateOf(0) }

        var swipeHudText by remember { mutableStateOf<String?>(null) }
        var swipeBrightnessPct by remember { mutableStateOf<Int?>(null) }
        var swipeVolumePct by remember { mutableStateOf<Int?>(null) }
        var aspectToastText by remember { mutableStateOf<String?>(null) }

        var showAudioDialog by remember { mutableStateOf(false) }
        var showSubtitleDialog by remember { mutableStateOf(false) }
        var showSubtitleSettingsDialog by remember { mutableStateOf(false) }
        var showAspectDialog by remember { mutableStateOf(false) }
        var showSpeedDialog by remember { mutableStateOf(false) }
        var showInfoDialog by remember { mutableStateOf(false) }

        var isDraggingSubtitles by remember { mutableStateOf(false) }
        var subtitleSettings by remember { mutableStateOf(SubtitleSettings()) }
        var currentRawCues by remember { mutableStateOf<List<Cue>>(emptyList()) }

        LaunchedEffect(Unit) {
            repository.subtitleSettings.collect { saved ->
                if (!isDraggingSubtitles) {
                    subtitleSettings = saved
                }
            }
        }

        fun updateSubtitleSettings(next: SubtitleSettings) {
            val clamped = next.clamped()
            subtitleSettings = clamped
            ioScope.launch { repository.saveSubtitleSettings(clamped) }
        }

        var aspectMode by rememberSaveable { mutableStateOf(AspectMode.BEST_FIT) }
        var currentSpeed by remember { mutableFloatStateOf(1.0f) }
        var decoderMode by remember { mutableStateOf(DecoderMode.AUTO) }
        var availableTracks by remember { mutableStateOf<Tracks?>(null) }
        var subtitlesDisabled by remember { mutableStateOf(false) }
        var externalSubtitles by remember { mutableStateOf<List<MediaItem.SubtitleConfiguration>>(emptyList()) }
        var videoFormatLabel by remember { mutableStateOf<String?>(null) }

        val decoderManager = remember { DecoderManager(DecoderMode.AUTO, DecoderMode.AUTO) }

        val player = remember {
            val heapCap = (Runtime.getRuntime().maxMemory() / 4)
                .coerceIn(32L * 1024 * 1024, 96L * 1024 * 1024)
                .toInt()
            val loadControl = DefaultLoadControl.Builder()
                .setBufferDurationsMs(20_000, 45_000, 1_000, 2_500)
                .setTargetBufferBytes(heapCap)
                .setPrioritizeTimeOverSizeThresholds(false)
                .build()

            val renderersFactory = NextRenderersFactory(context).setDecoderManager(decoderManager)
            val audioAttributes = AudioAttributes.Builder()
                .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
                .setUsage(C.USAGE_MEDIA)
                .build()

            ExoPlayer.Builder(context, renderersFactory)
                .setLoadControl(loadControl)
                .setAudioAttributes(audioAttributes, true)
                .setSeekBackIncrementMs(10_000L)
                .setSeekForwardIncrementMs(10_000L)
                .build().also { exo ->
                    exoPlayer = exo
                    decoderManager.attach(exo)
                }
        }

        // Subtitle file picker (.srt / .ass / .ssa / .vtt)
        val subtitlePicker = rememberLauncherForActivityResult(
            ActivityResultContracts.OpenDocument()
        ) { uri: Uri? ->
            if (uri == null) return@rememberLauncherForActivityResult
            runCatching {
                contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val fileName = resolveUriDisplayName(context, uri) ?: "External Subtitles"
            val subMime = guessSubtitleMimeType(fileName)
            val config = MediaItem.SubtitleConfiguration.Builder(uri)
                .setMimeType(subMime)
                .setLabel(fileName)
                .setSelectionFlags(C.SELECTION_FLAG_DEFAULT)
                .build()
            subtitlesDisabled = false
            val resumeAt = player.currentPosition.coerceAtLeast(0L)
            externalSubtitles = externalSubtitles + config
            player.trackSelectionParameters = player.trackSelectionParameters
                .buildUpon()
                .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
                .clearOverridesOfType(C.TRACK_TYPE_TEXT)
                .build()
            // Reload source cleanly at current position using cached stream session
            resumePositionMs = resumeAt
            reloadNonce++
            Toast.makeText(context, "Loaded subtitle: $fileName", Toast.LENGTH_SHORT).show()
        }

        // Player Listener
        DisposableEffect(player) {
            val listener = object : Player.Listener {
                override fun onPlaybackStateChanged(playbackState: Int) {
                    isBuffering = playbackState == Player.STATE_BUFFERING
                    if (playbackState == Player.STATE_READY) {
                        totalDurationMs = player.duration.coerceAtLeast(0L)
                        errorMessage = null
                        statusBanner = null
                    }
                }

                override fun onIsPlayingChanged(playing: Boolean) {
                    isPlaying = playing
                }

                override fun onCues(cueGroup: CueGroup) {
                    currentRawCues = cueGroup.cues
                }

                override fun onTracksChanged(tracks: Tracks) {
                    availableTracks = tracks
                    val videoTrack = tracks.groups
                        .firstOrNull { it.type == C.TRACK_TYPE_VIDEO && it.isSelected }
                        ?.let { grp ->
                            (0 until grp.length).firstOrNull { grp.isTrackSelected(it) }?.let { grp.getTrackFormat(it) }
                        }
                    if (videoTrack != null) {
                        val res = if (videoTrack.width > 0 && videoTrack.height > 0) "${videoTrack.width}×${videoTrack.height}" else null
                        val codec = videoTrack.sampleMimeType?.substringAfter('/')?.uppercase()
                        videoFormatLabel = listOfNotNull(res, codec).joinToString(" • ").takeIf { it.isNotBlank() }
                    }
                }

                override fun onPlayerError(error: PlaybackException) {
                    if (!fallbackToFfmpegExtractor && error.cause is UnrecognizedInputFormatException) {
                        fallbackToFfmpegExtractor = true
                        reloadNonce++
                        return
                    }
                    errorMessage = buildFriendlyPlaybackError(error, session)
                }
            }
            player.addListener(listener)
            onDispose {
                player.removeListener(listener)
                decoderManager.detach()
            }
        }

        // Initialize upstream download session and prepare MediaSource
        LaunchedEffect(request, reloadNonce, fallbackToFfmpegExtractor, subtitleSettings.useLibassForAss) {
            errorMessage = null
            isBuffering = true
            if (isLocalUri) {
                isInitializing = false
                val item = MediaItem.Builder()
                    .setUri(Uri.parse(request.url))
                    .setSubtitleConfigurations(externalSubtitles)
                    .build()
                val localFactory = DefaultDataSource.Factory(context)
                val baseFactory = DefaultMediaSourceFactory(localFactory, SmartExtractorsFactory(null))
                val mediaSourceFactory = if (subtitleSettings.useLibassForAss) {
                    baseFactory.withFfmpegSubtitles(localFactory)
                } else {
                    baseFactory
                }
                val source = mediaSourceFactory.createMediaSource(item)
                player.setMediaSource(source, resumePositionMs.coerceAtLeast(0L))
                player.prepare()
                player.playWhenReady = true
                return@LaunchedEffect
            }

            val s = session ?: return@LaunchedEffect
            isInitializing = !s.initialized
            try {
                withContext(Dispatchers.IO) {
                    s.ensureInitialized()
                }
                isInitializing = false
                onMetadataResolved(s.displayTitle, s.containerFormat)

                val source = buildMediaSourceForSession(
                    context = context,
                    session = s,
                    request = request,
                    externalSubtitles = externalSubtitles,
                    forceFfmpegExtractor = fallbackToFfmpegExtractor,
                    useLibassForAss = subtitleSettings.useLibassForAss
                )
                player.setMediaSource(source, resumePositionMs.coerceAtLeast(0L))
                player.prepare()
                player.playWhenReady = true
            } catch (e: StreamOpenException) {
                isInitializing = false
                isBuffering = false
                errorMessage = e.message ?: "Failed to open download endpoint"
            } catch (e: Exception) {
                isInitializing = false
                isBuffering = false
                errorMessage = "Could not connect to download endpoint:\n${e.localizedMessage ?: "Unknown network error"}"
            }
        }

        // Timeline polling loop
        LaunchedEffect(player) {
            while (true) {
                currentPositionMs = player.currentPosition.coerceAtLeast(0L)
                bufferedPositionMs = player.bufferedPosition.coerceAtLeast(0L)
                if (player.duration > 0L) totalDurationMs = player.duration
                delay(400)
            }
        }

        // Auto-hide controls & overlays
        LaunchedEffect(controlsVisible, isPlaying, isDraggingSubtitles, showAudioDialog, showSubtitleDialog, showSubtitleSettingsDialog, showAspectDialog, showSpeedDialog, showInfoDialog) {
            val modalOpen = showAudioDialog || showSubtitleDialog || showSubtitleSettingsDialog || showAspectDialog || showSpeedDialog || showInfoDialog
            if (controlsVisible && isPlaying && !modalOpen && !isDraggingSubtitles) {
                delay(4000)
                controlsVisible = false
            }
        }

        LaunchedEffect(unlockHintVisible) {
            if (unlockHintVisible) {
                delay(2500)
                unlockHintVisible = false
            }
        }

        LaunchedEffect(aspectToastText) {
            if (aspectToastText != null) {
                delay(1400)
                aspectToastText = null
            }
        }

        LaunchedEffect(doubleTapCounter) {
            if (doubleTapCounter > 0) {
                delay(800)
                doubleTapDeltaSec = 0
                doubleTapSide = 0
            }
        }

        fun performSkip(deltaMs: Long) {
            val cur = player.currentPosition.coerceAtLeast(0L)
            val dur = player.duration.takeIf { it > 0L } ?: Long.MAX_VALUE
            val target = (cur + deltaMs).coerceIn(0L, dur)

            val s = session
            if (s != null && !s.supportsRange && deltaMs > 0L) {
                // Non-Range 200 OK stream: check if target is within already indexed clusters or let pump catch up briefly
                scope.launch {
                    if (s.containerFormat == ContainerFormat.MKV || s.containerFormat == ContainerFormat.WEBM) {
                        s.scanMkvAhead()
                        val maxBufferedUs = s.mkvClusterIndex.maxBufferedTimeUs()
                        val targetUs = target * 1000L
                        if (targetUs > maxBufferedUs && !s.stats.value.isBufferingComplete) {
                            statusBanner = "Buffering forward..."
                            val deadline = System.currentTimeMillis() + 3500L
                            while (System.currentTimeMillis() < deadline) {
                                s.scanMkvAhead()
                                if (s.mkvClusterIndex.maxBufferedTimeUs() >= targetUs || s.stats.value.isBufferingComplete) break
                                delay(200)
                            }
                            statusBanner = null
                        }
                    }
                    player.seekTo(target)
                }
            } else {
                player.seekTo(target)
            }
        }

        // Track gesture drag state across Compose pointer callbacks
        var dragAxis by remember { mutableStateOf(DragGestureAxis.NONE) }
        var dragAccumX by remember { mutableFloatStateOf(0f) }
        var dragStartPosMs by remember { mutableLongStateOf(0L) }
        var dragTargetSeekMs by remember { mutableLongStateOf(0L) }
        var volumeFractionAccum by remember { mutableFloatStateOf(0f) }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black)
                .pointerInput(isLocked, isDraggingSubtitles) {
                    detectTapGestures(
                        onTap = {
                            if (isDraggingSubtitles) return@detectTapGestures
                            if (isLocked) {
                                unlockHintVisible = !unlockHintVisible
                            } else {
                                controlsVisible = !controlsVisible
                            }
                        },
                        onDoubleTap = { offset ->
                            if (isLocked || isDraggingSubtitles) return@detectTapGestures
                            val isLeft = offset.x < size.width / 2f
                            if (isLeft) {
                                performSkip(-10_000L)
                                doubleTapDeltaSec = if (doubleTapSide == -1) doubleTapDeltaSec - 10 else -10
                                doubleTapSide = -1
                            } else {
                                performSkip(10_000L)
                                doubleTapDeltaSec = if (doubleTapSide == 1) doubleTapDeltaSec + 10 else 10
                                doubleTapSide = 1
                            }
                            doubleTapCounter++
                        }
                    )
                }
                .pointerInput(isLocked, isDraggingSubtitles, totalDurationMs) {
                    detectDragGestures(
                        onDragStart = {
                            if (isDraggingSubtitles) return@detectDragGestures
                            dragAxis = DragGestureAxis.NONE
                            dragAccumX = 0f
                            volumeFractionAccum = 0f
                            dragStartPosMs = player.currentPosition.coerceAtLeast(0L)
                            dragTargetSeekMs = dragStartPosMs
                        },
                        onDragCancel = {
                            dragAxis = DragGestureAxis.NONE
                            swipeHudText = null
                            swipeBrightnessPct = null
                            swipeVolumePct = null
                        },
                        onDragEnd = {
                            if (dragAxis == DragGestureAxis.HORIZONTAL_SEEK && !isLocked && !isDraggingSubtitles) {
                                player.seekTo(dragTargetSeekMs)
                            }
                            dragAxis = DragGestureAxis.NONE
                            swipeHudText = null
                            swipeBrightnessPct = null
                            swipeVolumePct = null
                        },
                        onDrag = { change, dragAmount ->
                            if (isLocked || isDraggingSubtitles) return@detectDragGestures
                            change.consume()

                            if (dragAxis == DragGestureAxis.NONE) {
                                if (abs(dragAmount.x) > abs(dragAmount.y) && abs(dragAmount.x) > 3f) {
                                    dragAxis = DragGestureAxis.HORIZONTAL_SEEK
                                } else if (abs(dragAmount.y) > 3f) {
                                    dragAxis = if (change.position.x < size.width / 2f) {
                                        DragGestureAxis.VERTICAL_BRIGHTNESS
                                    } else {
                                        DragGestureAxis.VERTICAL_VOLUME
                                    }
                                }
                            }

                            when (dragAxis) {
                                DragGestureAxis.HORIZONTAL_SEEK -> {
                                    dragAccumX += dragAmount.x
                                    // Full screen swipe = 90 seconds seek window
                                    val deltaMs = ((dragAccumX / size.width) * 90_000f).toLong()
                                    val maxDur = totalDurationMs.takeIf { it > 0L } ?: (dragStartPosMs + 120_000L)
                                    dragTargetSeekMs = (dragStartPosMs + deltaMs).coerceIn(0L, maxDur)
                                    val diffSec = (dragTargetSeekMs - dragStartPosMs) / 1000L
                                    val sign = if (diffSec >= 0) "+" else ""
                                    swipeHudText = "${formatDurationMs(dragTargetSeekMs)}  (${sign}${diffSec}s)"
                                    swipeBrightnessPct = null
                                    swipeVolumePct = null
                                }
                                DragGestureAxis.VERTICAL_BRIGHTNESS -> {
                                    val delta = -dragAmount.y / size.height
                                    onBrightnessDelta(delta)
                                    val lp = (context as? ComponentActivity)?.window?.attributes?.screenBrightness ?: 0.5f
                                    val pct = if (lp < 0f) 50 else (lp * 100).toInt().coerceIn(1, 100)
                                    swipeBrightnessPct = pct
                                    swipeVolumePct = null
                                    swipeHudText = null
                                }
                                DragGestureAxis.VERTICAL_VOLUME -> {
                                    val maxVol = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                                    val curVol = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC)
                                    val delta = -dragAmount.y / size.height
                                    volumeFractionAccum += delta * maxVol
                                    val step = volumeFractionAccum.toInt()
                                    if (step != 0) {
                                        volumeFractionAccum -= step
                                        val nextVol = (curVol + step).coerceIn(0, maxVol)
                                        audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, nextVol, 0)
                                        swipeVolumePct = (nextVol * 100) / maxVol
                                    } else {
                                        swipeVolumePct = (curVol * 100) / maxVol
                                    }
                                    swipeBrightnessPct = null
                                    swipeHudText = null
                                }
                                DragGestureAxis.NONE -> Unit
                            }
                        }
                    )
                }
        ) {
            // Video surface (built-in SubtitleView hidden; custom SubtitleView below controls size, transparency & position)
            AndroidView(
                factory = { ctx ->
                    PlayerView(ctx).apply {
                        this.player = player
                        useController = false
                        keepScreenOn = true
                        subtitleView?.visibility = View.GONE
                    }
                },
                update = { view ->
                    view.resizeMode = aspectMode.resizeMode
                    view.subtitleView?.visibility = View.GONE
                },
                modifier = aspectMode.ratio
                    ?.let { Modifier.align(Alignment.Center).aspectRatio(it) }
                    ?: Modifier.fillMaxSize()
            )

            // Custom positioned & styled SubtitleView (supports transparent background, size, and any screen location)
            AndroidView(
                factory = { ctx -> SubtitleView(ctx) },
                update = { subView ->
                    val useEmbedded = subtitleSettings.useLibassForAss
                    subView.setApplyEmbeddedStyles(useEmbedded)
                    subView.setApplyEmbeddedFontSizes(useEmbedded)
                    subView.setStyle(SubtitleCueTransformer.buildCaptionStyle(subtitleSettings))
                    subView.setFixedTextSize(
                        TypedValue.COMPLEX_UNIT_SP,
                        SubtitleCueTransformer.computeTextSizeSp(subtitleSettings)
                    )

                    val sourceCues = when {
                        subtitlesDisabled && !isDraggingSubtitles -> emptyList()
                        isDraggingSubtitles && currentRawCues.isEmpty() -> listOf(
                            Cue.Builder()
                                .setText("Drag anywhere to move subtitles\nPinch or tap - / + to resize")
                                .build()
                        )
                        else -> currentRawCues
                    }

                    if (SubtitleCueTransformer.hasFullFrameBitmap(sourceCues)) {
                        subView.translationX = (subtitleSettings.horizontalPosition - 0.50f) * subView.width * 0.8f
                        subView.translationY = (subtitleSettings.verticalPosition - 0.90f) * subView.height * 0.8f
                        subView.setCues(sourceCues)
                    } else {
                        subView.translationX = 0f
                        subView.translationY = 0f
                        subView.setCues(SubtitleCueTransformer.applyToCues(sourceCues, subtitleSettings))
                    }
                },
                modifier = Modifier.fillMaxSize()
            )

            // Double-tap -10s / +10s overlays
            if (doubleTapSide == -1 && doubleTapDeltaSec != 0) {
                Box(
                    modifier = Modifier
                        .fillMaxHeight()
                        .fillMaxWidth(0.42f)
                        .align(Alignment.CenterStart)
                        .background(
                            Color.White.copy(alpha = 0.14f),
                            RoundedCornerShape(topEnd = 120.dp, bottomEnd = 120.dp)
                        ),
                    contentAlignment = Alignment.Center
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(Icons.Rounded.FastRewind, contentDescription = null, tint = Color.White, modifier = Modifier.size(44.dp))
                        Text("${doubleTapDeltaSec}s", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 18.sp)
                    }
                }
            }
            if (doubleTapSide == 1 && doubleTapDeltaSec != 0) {
                Box(
                    modifier = Modifier
                        .fillMaxHeight()
                        .fillMaxWidth(0.42f)
                        .align(Alignment.CenterEnd)
                        .background(
                            Color.White.copy(alpha = 0.14f),
                            RoundedCornerShape(topStart = 120.dp, bottomStart = 120.dp)
                        ),
                    contentAlignment = Alignment.Center
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(Icons.Rounded.FastForward, contentDescription = null, tint = Color.White, modifier = Modifier.size(44.dp))
                        Text("+${doubleTapDeltaSec}s", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 18.sp)
                    }
                }
            }

            // Swipe HUDs (Seek / Brightness / Volume)
            swipeHudText?.let { text ->
                HudPill(modifier = Modifier.align(Alignment.Center)) {
                    Text(text, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 18.sp, fontFamily = FontFamily.Monospace)
                }
            }
            swipeBrightnessPct?.let { pct ->
                HudPill(modifier = Modifier.align(Alignment.Center)) {
                    Icon(Icons.Rounded.BrightnessMedium, contentDescription = null, tint = Color(0xFFFFD166), modifier = Modifier.size(26.dp))
                    Spacer(Modifier.width(10.dp))
                    Text("Brightness $pct%", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                }
            }
            swipeVolumePct?.let { pct ->
                HudPill(modifier = Modifier.align(Alignment.Center)) {
                    Icon(
                        imageVector = if (pct == 0) Icons.AutoMirrored.Rounded.VolumeMute else Icons.AutoMirrored.Rounded.VolumeUp,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.secondary,
                        modifier = Modifier.size(26.dp)
                    )
                    Spacer(Modifier.width(10.dp))
                    Text("Volume $pct%", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                }
            }

            // Aspect ratio badge toast
            aspectToastText?.let { label ->
                HudPill(
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .padding(top = 72.dp)
                ) {
                    Icon(Icons.Rounded.AspectRatio, contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Aspect Ratio: $label", color = Color.White, fontWeight = FontWeight.SemiBold)
                }
            }

            // Status / Buffering indicator
            if ((isInitializing || isBuffering || statusBanner != null) && errorMessage == null && !inPipMode) {
                if (!controlsVisible || isInitializing || statusBanner != null) {
                    HudPill(
                        modifier = Modifier
                            .align(Alignment.Center)
                            .padding(horizontal = 24.dp)
                    ) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(24.dp),
                            strokeWidth = 3.dp,
                            color = MaterialTheme.colorScheme.primary
                        )
                        Spacer(Modifier.width(12.dp))
                        val label = when {
                            statusBanner != null -> statusBanner!!
                            isInitializing -> "Probing download endpoint..."
                            !isLocalUri && !stats.supportsRange && stats.bufferedBytes > 0 ->
                                "Streaming buffer (${formatBytes(stats.bufferedBytes)} • ${formatBytes(stats.speedBytesPerSec)}/s)"
                            else -> "Buffering stream..."
                        }
                        Text(
                            text = label,
                            color = Color.White,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
            }

            // Error Overlay
            errorMessage?.let { msg ->
                Surface(
                    color = Color(0xEE101624),
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(24.dp)
                ) {
                    Column(
                        modifier = Modifier
                            .verticalScroll(rememberScrollState())
                            .padding(22.dp),
                        horizontalAlignment = Alignment.CenterHorizontally
                    ) {
                        Icon(Icons.Rounded.ErrorOutline, contentDescription = null, tint = MaterialTheme.colorScheme.error, modifier = Modifier.size(44.dp))
                        Spacer(Modifier.height(10.dp))
                        Text("Stream Playback Error", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = Color.White)
                        Spacer(Modifier.height(8.dp))
                        Text(msg, color = Color(0xFFD1D9E6), textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyMedium)
                        Spacer(Modifier.height(18.dp))
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                            verticalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Button(onClick = {
                                errorMessage = null
                                resumePositionMs = player.currentPosition.coerceAtLeast(0L)
                                sessionResetNonce++
                                reloadNonce++
                            }) {
                                Text("Retry Stream")
                            }
                            if (!isLocalUri) {
                                OutlinedButton(onClick = onOpenExternal) {
                                    Text("External Player")
                                }
                            }
                            OutlinedButton(onClick = onBack) {
                                Text("Back")
                            }
                        }
                    }
                }
            }

            // Lock overlay button when screen is locked
            if (isLocked && unlockHintVisible && !inPipMode) {
                Surface(
                    color = Color.Black.copy(alpha = 0.75f),
                    shape = CircleShape,
                    modifier = Modifier
                        .align(Alignment.CenterStart)
                        .padding(start = 24.dp)
                ) {
                    IconButton(onClick = {
                        isLocked = false
                        controlsVisible = true
                    }) {
                        Icon(Icons.Rounded.LockOpen, contentDescription = "Unlock screen", tint = Color.White)
                    }
                }
            }

            // Interactive drag-to-place & pinch-to-resize subtitle overlay
            if (isDraggingSubtitles && !inPipMode) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.25f))
                        .pointerInput(Unit) {
                            detectTransformGestures { _, pan, zoom, _ ->
                                val nextH = subtitleSettings.horizontalPosition + (pan.x / size.width.coerceAtLeast(1))
                                val nextV = subtitleSettings.verticalPosition + (pan.y / size.height.coerceAtLeast(1))
                                val nextScale = subtitleSettings.textSizeScale * zoom
                                updateSubtitleSettings(
                                    subtitleSettings.copy(
                                        horizontalPosition = nextH,
                                        verticalPosition = nextV,
                                        textSizeScale = nextScale
                                    )
                                )
                            }
                        }
                ) {
                    Surface(
                        color = Color(0xDD101624),
                        shape = RoundedCornerShape(16.dp),
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                            .padding(top = 12.dp, start = 12.dp, end = 12.dp)
                            .widthIn(max = 580.dp)
                    ) {
                        Column(
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            val xPct = (subtitleSettings.horizontalPosition * 100f).roundToInt()
                            val yPct = (subtitleSettings.verticalPosition * 100f).roundToInt()
                            val sPct = (subtitleSettings.textSizeScale * 100f).roundToInt()
                            val bgPct = (subtitleSettings.backgroundOpacity * 100f).roundToInt()
                            Text(
                                text = "Drag subtitles anywhere • X:$xPct% Y:$yPct% • Size:$sPct%",
                                color = Color.White,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                                textAlign = TextAlign.Center
                            )
                            FlowRow(
                                horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
                                verticalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                ToolbarChipButton(
                                    icon = Icons.Rounded.Tune,
                                    label = "Size -",
                                    onClick = {
                                        updateSubtitleSettings(
                                            subtitleSettings.copy(textSizeScale = subtitleSettings.textSizeScale - 0.12f)
                                        )
                                    }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.Tune,
                                    label = "Size +",
                                    onClick = {
                                        updateSubtitleSettings(
                                            subtitleSettings.copy(textSizeScale = subtitleSettings.textSizeScale + 0.12f)
                                        )
                                    }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.Subtitles,
                                    label = if (bgPct == 0) "BG: Transparent" else "BG: $bgPct%",
                                    onClick = {
                                        val nextBg = when {
                                            subtitleSettings.backgroundOpacity < 0.05f -> 0.25f
                                            subtitleSettings.backgroundOpacity < 0.40f -> 0.50f
                                            subtitleSettings.backgroundOpacity < 0.70f -> 0.80f
                                            else -> 0f
                                        }
                                        updateSubtitleSettings(subtitleSettings.copy(backgroundOpacity = nextBg))
                                    }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.RestartAlt,
                                    label = "Reset",
                                    onClick = { updateSubtitleSettings(SubtitleSettings()) }
                                )
                                Button(onClick = {
                                    isDraggingSubtitles = false
                                    controlsVisible = true
                                }) {
                                    Icon(Icons.Rounded.Check, contentDescription = null, modifier = Modifier.size(16.dp))
                                    Spacer(Modifier.width(4.dp))
                                    Text("Done")
                                }
                            }
                        }
                    }
                }
            }

            // Main VLC-style Controller Overlay
            AnimatedVisibility(
                visible = controlsVisible && !isLocked && !inPipMode && !isDraggingSubtitles,
                enter = fadeIn(),
                exit = fadeOut(),
                modifier = Modifier.fillMaxSize()
            ) {
                BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
                    val isCompact = maxWidth < 560.dp

                    // Top gradient & bar (2 balanced rows on narrow portrait so title never gets crushed)
                    Column(
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .fillMaxWidth()
                            .background(
                                Brush.verticalGradient(
                                    listOf(Color.Black.copy(alpha = 0.82f), Color.Transparent)
                                )
                            )
                            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                            .padding(horizontal = 8.dp, vertical = 6.dp)
                    ) {
                        val streamSubtitle = if (!isLocalUri && session?.initialized == true) {
                            val modeTag = if (stats.supportsRange) "Stream 206" else "Live Buffer 200"
                            "${stats.containerFormat.label} • $modeTag • ${formatBytes(stats.speedBytesPerSec)}/s"
                        } else null

                        if (isCompact) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                IconButton(onClick = onBack, modifier = Modifier.size(40.dp)) {
                                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back", tint = Color.White)
                                }
                                Text(
                                    text = stats.displayTitle.ifBlank { request.title ?: "Stream Video" },
                                    color = Color.White,
                                    fontWeight = FontWeight.SemiBold,
                                    fontSize = 15.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f).padding(horizontal = 6.dp)
                                )
                                IconButton(
                                    onClick = {
                                        isLocked = true
                                        controlsVisible = false
                                        unlockHintVisible = true
                                    },
                                    modifier = Modifier.size(40.dp)
                                ) {
                                    Icon(Icons.Rounded.Lock, contentDescription = "Lock controls", tint = Color.White)
                                }
                            }
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(start = 12.dp, end = 4.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text(
                                    text = streamSubtitle ?: "Local Playback",
                                    color = Color(0xFF94A3B8),
                                    fontSize = 11.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f)
                                )
                                IconButton(onClick = { showInfoDialog = true }, modifier = Modifier.size(36.dp)) {
                                    Icon(Icons.Rounded.Info, contentDescription = "Stream info", tint = Color.White, modifier = Modifier.size(20.dp))
                                }
                                IconButton(onClick = onEnterPip, modifier = Modifier.size(36.dp)) {
                                    Icon(Icons.Rounded.PictureInPictureAlt, contentDescription = "Picture in Picture", tint = Color.White, modifier = Modifier.size(20.dp))
                                }
                            }
                        } else {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                IconButton(onClick = onBack) {
                                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back", tint = Color.White)
                                }
                                Column(modifier = Modifier.weight(1f).padding(horizontal = 4.dp)) {
                                    Text(
                                        text = stats.displayTitle.ifBlank { request.title ?: "Stream Video" },
                                        color = Color.White,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis
                                    )
                                    streamSubtitle?.let { sub ->
                                        Text(
                                            text = sub,
                                            color = Color(0xFF94A3B8),
                                            fontSize = 11.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis
                                        )
                                    }
                                }
                                IconButton(onClick = { showInfoDialog = true }) {
                                    Icon(Icons.Rounded.Info, contentDescription = "Stream info", tint = Color.White)
                                }
                                IconButton(onClick = onEnterPip) {
                                    Icon(Icons.Rounded.PictureInPictureAlt, contentDescription = "Picture in Picture", tint = Color.White)
                                }
                                IconButton(onClick = {
                                    isLocked = true
                                    controlsVisible = false
                                    unlockHintVisible = true
                                }) {
                                    Icon(Icons.Rounded.Lock, contentDescription = "Lock controls", tint = Color.White)
                                }
                            }
                        }
                    }

                    // Center VLC Play / Pause & -10s / +10s controls
                    Row(
                        modifier = Modifier.align(Alignment.Center),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(if (isCompact) 18.dp else 36.dp)
                    ) {
                        Surface(
                            color = Color.Black.copy(alpha = 0.50f),
                            shape = CircleShape
                        ) {
                            IconButton(
                                onClick = { performSkip(-10_000L) },
                                modifier = Modifier.size(if (isCompact) 48.dp else 56.dp)
                            ) {
                                Icon(Icons.Rounded.Replay10, contentDescription = "Back 10 seconds", tint = Color.White, modifier = Modifier.size(if (isCompact) 30.dp else 34.dp))
                            }
                        }

                        FilledIconButton(
                            onClick = { if (player.isPlaying) player.pause() else player.play() },
                            modifier = Modifier.size(if (isCompact) 64.dp else 72.dp)
                        ) {
                            if (isBuffering && errorMessage == null) {
                                CircularProgressIndicator(
                                    modifier = Modifier.size(if (isCompact) 30.dp else 34.dp),
                                    strokeWidth = 3.dp,
                                    color = MaterialTheme.colorScheme.onPrimary
                                )
                            } else {
                                Icon(
                                    imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                    contentDescription = if (isPlaying) "Pause" else "Play",
                                    modifier = Modifier.size(if (isCompact) 36.dp else 40.dp)
                                )
                            }
                        }

                        Surface(
                            color = Color.Black.copy(alpha = 0.50f),
                            shape = CircleShape
                        ) {
                            IconButton(
                                onClick = { performSkip(10_000L) },
                                modifier = Modifier.size(if (isCompact) 48.dp else 56.dp)
                            ) {
                                Icon(Icons.Rounded.Forward10, contentDescription = "Forward 10 seconds", tint = Color.White, modifier = Modifier.size(if (isCompact) 30.dp else 34.dp))
                            }
                        }
                    }

                    // Bottom gradient, seekbar & VLC toolbar
                    Column(
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .background(
                                Brush.verticalGradient(
                                    listOf(Color.Transparent, Color.Black.copy(alpha = 0.88f))
                                )
                            )
                            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal))
                            .padding(horizontal = if (isCompact) 12.dp else 16.dp, vertical = 10.dp),
                        verticalArrangement = Arrangement.spacedBy(if (isCompact) 6.dp else 4.dp)
                    ) {
                        val safeMax = maxOf(1f, totalDurationMs.toFloat())
                        val safePos = currentPositionMs.toFloat().coerceIn(0f, safeMax)
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                text = formatDurationMs(currentPositionMs),
                                color = Color.White,
                                fontSize = if (isCompact) 11.sp else 12.sp,
                                fontFamily = FontFamily.Monospace
                            )
                            Slider(
                                value = safePos,
                                onValueChange = { newPos ->
                                    val target = newPos.toLong()
                                    currentPositionMs = target
                                    player.seekTo(target)
                                },
                                valueRange = 0f..safeMax,
                                modifier = Modifier
                                    .weight(1f)
                                    .padding(horizontal = if (isCompact) 6.dp else 10.dp),
                                colors = SliderDefaults.colors(
                                    thumbColor = MaterialTheme.colorScheme.primary,
                                    activeTrackColor = MaterialTheme.colorScheme.primary,
                                    inactiveTrackColor = Color.White.copy(alpha = 0.3f)
                                )
                            )
                            Text(
                                text = if (totalDurationMs > 0L) formatDurationMs(totalDurationMs) else "--:--",
                                color = Color.White,
                                fontSize = if (isCompact) 11.sp else 12.sp,
                                fontFamily = FontFamily.Monospace
                            )
                        }

                        if (isCompact) {
                            // Clean 3x2 grid in portrait so all 6 controls stay visible without scrolling
                            Column(
                                modifier = Modifier.fillMaxWidth(),
                                verticalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    ToolbarChipButton(
                                        icon = Icons.Rounded.Audiotrack,
                                        label = "Audio",
                                        modifier = Modifier.weight(1f),
                                        onClick = { showAudioDialog = true }
                                    )
                                    ToolbarChipButton(
                                        icon = Icons.Rounded.Subtitles,
                                        label = "Subtitles",
                                        modifier = Modifier.weight(1f),
                                        onClick = { showSubtitleDialog = true }
                                    )
                                    ToolbarChipButton(
                                        icon = Icons.Rounded.Tune,
                                        label = "Sub Style",
                                        modifier = Modifier.weight(1f),
                                        onClick = { showSubtitleSettingsDialog = true }
                                    )
                                }
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                                ) {
                                    ToolbarChipButton(
                                        icon = Icons.Rounded.AspectRatio,
                                        label = aspectMode.shortLabel,
                                        modifier = Modifier.weight(1f),
                                        onClick = { showAspectDialog = true }
                                    )
                                    ToolbarChipButton(
                                        icon = Icons.Rounded.Speed,
                                        label = "${currentSpeed}x",
                                        modifier = Modifier.weight(1f),
                                        onClick = { showSpeedDialog = true }
                                    )
                                    ToolbarChipButton(
                                        icon = Icons.Rounded.ScreenRotation,
                                        label = "Rotate",
                                        modifier = Modifier.weight(1f),
                                        onClick = onToggleOrientation
                                    )
                                }
                            }
                        } else {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .horizontalScroll(rememberScrollState()),
                                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                ToolbarChipButton(
                                    icon = Icons.Rounded.Audiotrack,
                                    label = "Audio",
                                    onClick = { showAudioDialog = true }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.Subtitles,
                                    label = "Subtitles",
                                    onClick = { showSubtitleDialog = true }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.Tune,
                                    label = "Sub Style",
                                    onClick = { showSubtitleSettingsDialog = true }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.AspectRatio,
                                    label = aspectMode.shortLabel,
                                    onClick = { showAspectDialog = true }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.Speed,
                                    label = "${currentSpeed}x",
                                    onClick = { showSpeedDialog = true }
                                )
                                ToolbarChipButton(
                                    icon = Icons.Rounded.ScreenRotation,
                                    label = "Rotate",
                                    onClick = onToggleOrientation
                                )
                            }
                        }
                    }
                }
            }
        }

        // Dialogs
        if (showAudioDialog) {
            AudioTrackDialog(
                tracks = extractTrackOptions(availableTracks, C.TRACK_TYPE_AUDIO),
                activeDecoderMode = decoderMode,
                onSelectTrack = { group, index ->
                    player.trackSelectionParameters = player.trackSelectionParameters
                        .buildUpon()
                        .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, false)
                        .setOverrideForType(TrackSelectionOverride(group, index))
                        .build()
                },
                onSelectDecoderMode = { mode ->
                    decoderMode = mode
                    decoderManager.selectAudioDecoder(mode)
                    decoderManager.selectVideoDecoder(mode)
                },
                onDismiss = { showAudioDialog = false }
            )
        }

        if (showSubtitleDialog) {
            SubtitleTrackDialog(
                tracks = extractTrackOptions(availableTracks, C.TRACK_TYPE_TEXT),
                subtitlesDisabled = subtitlesDisabled,
                onDisableSubtitles = {
                    subtitlesDisabled = true
                    player.trackSelectionParameters = player.trackSelectionParameters
                        .buildUpon()
                        .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
                        .build()
                },
                onSelectTrack = { group, index ->
                    subtitlesDisabled = false
                    player.trackSelectionParameters = player.trackSelectionParameters
                        .buildUpon()
                        .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false)
                        .setOverrideForType(TrackSelectionOverride(group, index))
                        .build()
                },
                onPickExternalSubtitle = {
                    subtitlePicker.launch(arrayOf("*/*"))
                },
                onOpenSubtitleSettings = {
                    showSubtitleSettingsDialog = true
                },
                onDismiss = { showSubtitleDialog = false }
            )
        }

        if (showSubtitleSettingsDialog) {
            SubtitleSettingsDialog(
                settings = subtitleSettings,
                onUpdateSettings = { next ->
                    if (next.useLibassForAss != subtitleSettings.useLibassForAss) {
                        resumePositionMs = player.currentPosition.coerceAtLeast(0L)
                    }
                    updateSubtitleSettings(next)
                },
                onEnterDragPositionMode = {
                    controlsVisible = false
                    isDraggingSubtitles = true
                },
                onResetDefaults = {
                    if (subtitleSettings.useLibassForAss) {
                        resumePositionMs = player.currentPosition.coerceAtLeast(0L)
                    }
                    updateSubtitleSettings(SubtitleSettings())
                },
                onDismiss = { showSubtitleSettingsDialog = false }
            )
        }

        if (showAspectDialog) {
            AspectRatioDialog(
                currentMode = aspectMode,
                onSelect = { selected ->
                    aspectMode = selected
                    aspectToastText = selected.label
                },
                onDismiss = { showAspectDialog = false }
            )
        }

        if (showSpeedDialog) {
            PlaybackSpeedDialog(
                currentSpeed = currentSpeed,
                onSelect = { speed ->
                    currentSpeed = speed
                    player.setPlaybackSpeed(speed)
                },
                onDismiss = { showSpeedDialog = false }
            )
        }

        if (showInfoDialog) {
            StreamInfoDialog(
                stats = stats,
                videoFormatLabel = videoFormatLabel,
                isLocalFile = isLocalUri,
                onOpenExternal = onOpenExternal,
                onDismiss = { showInfoDialog = false }
            )
        }
    }

    @Composable
    private fun HudPill(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
        Surface(
            color = Color.Black.copy(alpha = 0.78f),
            shape = RoundedCornerShape(14.dp),
            modifier = modifier
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 18.dp, vertical = 11.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                content()
            }
        }
    }

    @Composable
    private fun ToolbarChipButton(
        icon: androidx.compose.ui.graphics.vector.ImageVector,
        label: String,
        modifier: Modifier = Modifier,
        onClick: () -> Unit
    ) {
        Surface(
            onClick = onClick,
            color = Color.White.copy(alpha = 0.14f),
            shape = RoundedCornerShape(10.dp),
            modifier = modifier
        ) {
            Row(
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center
            ) {
                Icon(icon, contentDescription = label, tint = Color.White, modifier = Modifier.size(17.dp))
                Spacer(Modifier.width(5.dp))
                Text(label, color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }

    @OptIn(UnstableApi::class)
    private fun buildMediaSourceForSession(
        context: Context,
        session: DownloadEndpointSession,
        request: StreamRequest,
        externalSubtitles: List<MediaItem.SubtitleConfiguration>,
        forceFfmpegExtractor: Boolean,
        useLibassForAss: Boolean
    ): MediaSource {
        val item = MediaItem.Builder()
            .setUri(Uri.parse(session.resolvedUrl))
            .setSubtitleConfigurations(externalSubtitles)
            .build()

        val originHeaders = request.buildOriginHeaders()
        return when {
            session.containerFormat == ContainerFormat.HLS -> {
                val httpFactory = DefaultHttpDataSource.Factory()
                    .setUserAgent(request.userAgent)
                    .setDefaultRequestProperties(originHeaders)
                    .setAllowCrossProtocolRedirects(true)
                HlsMediaSource.Factory(httpFactory).createMediaSource(item)
            }
            session.containerFormat == ContainerFormat.DASH -> {
                val httpFactory = DefaultHttpDataSource.Factory()
                    .setUserAgent(request.userAgent)
                    .setDefaultRequestProperties(originHeaders)
                    .setAllowCrossProtocolRedirects(true)
                DashMediaSource.Factory(httpFactory).createMediaSource(item)
            }
            forceFfmpegExtractor || session.containerFormat == ContainerFormat.AVI -> {
                val dataFactory = DownloadEndpointDataSource.Factory(session)
                FfmpegMediaSourceFactory(dataFactory).createMediaSource(item)
            }
            else -> {
                val dataFactory = DownloadEndpointDataSource.Factory(session)
                val baseFactory = DefaultMediaSourceFactory(dataFactory, SmartExtractorsFactory(session))
                if (useLibassForAss) {
                    baseFactory.withFfmpegSubtitles(dataFactory).createMediaSource(item)
                } else {
                    baseFactory.createMediaSource(item)
                }
            }
        }
    }

    private fun buildFriendlyPlaybackError(error: PlaybackException, session: DownloadEndpointSession?): String {
        val cause = error.cause
        return when {
            cause is StreamOpenException -> cause.message ?: "Unable to stream download endpoint"
            error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED ||
                error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT ->
                "Network connection interrupted while streaming.\n(${error.localizedMessage ?: "Timeout"})"
            session != null && !session.supportsRange && session.containerFormat == ContainerFormat.MP4 ->
                "This download endpoint blocked Range requests and the MP4 index could not be read yet.\n(${error.localizedMessage ?: "Retry"})"
            else -> "Could not play stream (${error.errorCodeName}).\n${error.localizedMessage ?: ""}"
        }
    }

    private fun resolveUriDisplayName(context: Context, uri: Uri): String? {
        return runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0) else null
            }
        }.getOrNull() ?: uri.lastPathSegment
    }

    private fun guessSubtitleMimeType(fileName: String): String {
        val lower = fileName.lowercase()
        return when {
            lower.endsWith(".ass") || lower.endsWith(".ssa") -> MimeTypes.TEXT_SSA
            lower.endsWith(".vtt") -> MimeTypes.TEXT_VTT
            lower.endsWith(".ttml") || lower.endsWith(".xml") -> MimeTypes.APPLICATION_TTML
            else -> MimeTypes.APPLICATION_SUBRIP
        }
    }

    companion object {
        const val EXTRA_REQUEST_JSON = "extra_request_json"
        const val EXTRA_URL = "extra_url"
        const val EXTRA_TITLE = "extra_title"
        const val EXTRA_START_POSITION_MS = "extra_start_position_ms"
        private const val STATE_POSITION = "state_position_ms"

        fun createIntent(
            context: Context,
            request: StreamRequest,
            startPositionMs: Long = 0L
        ): Intent = Intent(context, VideoPlayerActivity::class.java).apply {
            putExtra(EXTRA_REQUEST_JSON, Json.encodeToString(request))
            putExtra(EXTRA_URL, request.url)
            request.title?.let { putExtra(EXTRA_TITLE, it) }
            putExtra(EXTRA_START_POSITION_MS, startPositionMs)
        }
    }
}
