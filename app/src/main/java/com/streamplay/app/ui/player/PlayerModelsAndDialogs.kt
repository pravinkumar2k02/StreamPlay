package com.streamplay.app.ui.player

import androidx.annotation.OptIn
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.AspectRatio
import androidx.compose.material.icons.rounded.Audiotrack
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ClosedCaptionDisabled
import androidx.compose.material.icons.rounded.FileOpen
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Subtitles
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.TrackGroup
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.AspectRatioFrameLayout
import com.streamplay.app.stream.StreamStats
import io.github.anilbeesetti.nextlib.media3ext.ffdecoder.DecoderMode
import java.util.Locale

@OptIn(UnstableApi::class)
enum class AspectMode(
    val label: String,
    val shortLabel: String,
    val resizeMode: Int,
    val ratio: Float? = null
) {
    BEST_FIT("Best fit (original)", "Fit", AspectRatioFrameLayout.RESIZE_MODE_FIT),
    FIT_SCREEN("Fit screen (crop)", "Crop", AspectRatioFrameLayout.RESIZE_MODE_ZOOM),
    FILL("Fill / stretch", "Stretch", AspectRatioFrameLayout.RESIZE_MODE_FILL),
    RATIO_16_9("16:9", "16:9", AspectRatioFrameLayout.RESIZE_MODE_FILL, 16f / 9f),
    RATIO_4_3("4:3", "4:3", AspectRatioFrameLayout.RESIZE_MODE_FILL, 4f / 3f),
    RATIO_21_9("21:9 (Ultrawide)", "21:9", AspectRatioFrameLayout.RESIZE_MODE_FILL, 21f / 9f),
    RATIO_18_9("18:9", "18:9", AspectRatioFrameLayout.RESIZE_MODE_FILL, 18f / 9f),
    RATIO_1_1("1:1", "1:1", AspectRatioFrameLayout.RESIZE_MODE_FILL, 1f);

    fun next(): AspectMode {
        val all = entries
        return all[(ordinal + 1) % all.size]
    }
}

data class TrackOption(
    val group: TrackGroup,
    val trackIndex: Int,
    val title: String,
    val subtitle: String?,
    val selected: Boolean
)

fun extractTrackOptions(tracks: Tracks?, trackType: Int): List<TrackOption> {
    if (tracks == null) return emptyList()
    val result = mutableListOf<TrackOption>()
    var counter = 1
    tracks.groups.forEach { group ->
        if (group.type == trackType) {
            for (i in 0 until group.length) {
                val fmt = group.getTrackFormat(i)
                val selected = group.isTrackSelected(i)
                val langName = fmt.language
                    ?.takeIf { it.isNotBlank() && it != "und" }
                    ?.let { Locale.forLanguageTag(it).getDisplayLanguage(Locale.ENGLISH).ifBlank { it } }
                val baseLabel = when {
                    !fmt.label.isNullOrBlank() && langName != null && !fmt.label!!.contains(langName, ignoreCase = true) ->
                        "${fmt.label} ($langName)"
                    !fmt.label.isNullOrBlank() -> fmt.label!!
                    langName != null -> langName
                    else -> if (trackType == C.TRACK_TYPE_AUDIO) "Audio Track $counter" else "Subtitle $counter"
                }
                val meta = formatTrackMetadata(fmt, trackType)
                result.add(TrackOption(group.mediaTrackGroup, i, baseLabel, meta, selected))
                counter++
            }
        }
    }
    return result
}

private fun formatTrackMetadata(format: Format, trackType: Int): String? {
    val parts = mutableListOf<String>()
    // Subtitles parsed while loading report an internal type; their real format is kept in `codecs`.
    val mime = if (format.sampleMimeType == MimeTypes.APPLICATION_MEDIA3_CUES) format.codecs else format.sampleMimeType
    friendlyCodecName(mime)?.let { parts.add(it) }
    if (trackType == C.TRACK_TYPE_AUDIO) {
        when (format.channelCount) {
            1 -> parts.add("Mono")
            2 -> parts.add("Stereo")
            6 -> parts.add("5.1")
            8 -> parts.add("7.1")
            in 3..16 -> parts.add("${format.channelCount}ch")
        }
        if (format.bitrate > 0) parts.add("${format.bitrate / 1000} kbps")
    }
    return parts.takeIf { it.isNotEmpty() }?.joinToString(" • ")
}

internal fun friendlyCodecName(mime: String?): String? = when (mime?.lowercase()) {
    "video/avc" -> "H.264"
    "video/hevc" -> "HEVC"
    "video/x-vnd.on2.vp8" -> "VP8"
    "video/x-vnd.on2.vp9" -> "VP9"
    "video/av01" -> "AV1"
    "video/mp4v-es" -> "MPEG-4"
    "video/mpeg2" -> "MPEG-2"
    "video/dolby-vision" -> "Dolby Vision"
    "audio/mp4a-latm", "audio/aac" -> "AAC"
    "audio/ac3" -> "AC-3"
    "audio/eac3", "audio/eac3-joc" -> "E-AC-3"
    "audio/vnd.dts", "audio/vnd.dts.hd" -> "DTS"
    "audio/true-hd" -> "TrueHD"
    "audio/opus" -> "Opus"
    "audio/vorbis" -> "Vorbis"
    "audio/flac" -> "FLAC"
    "audio/mpeg" -> "MP3"
    "text/x-ssa" -> "ASS/SSA"
    "application/x-subrip" -> "SRT"
    "text/vtt" -> "WebVTT"
    "application/pgs" -> "PGS"
    "application/vobsub" -> "VobSub"
    "application/dvbsubs" -> "DVB"
    "application/ttml+xml" -> "TTML"
    else -> mime?.substringAfter('/')?.uppercase()
}

@kotlin.OptIn(ExperimentalLayoutApi::class)
@Composable
fun AudioTrackDialog(
    tracks: List<TrackOption>,
    activeDecoderMode: DecoderMode,
    onSelectTrack: (TrackGroup, Int) -> Unit,
    onSelectDecoderMode: (DecoderMode) -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Icons.Rounded.Audiotrack, contentDescription = null) },
        title = { Text("Audio Track", fontWeight = FontWeight.Bold) },
        text = {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                if (tracks.isEmpty()) {
                    Text(
                        "No selectable audio tracks found yet.",
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(vertical = 8.dp)
                    )
                } else {
                    tracks.forEach { option ->
                        SelectableDialogRow(
                            title = option.title,
                            subtitle = option.subtitle,
                            selected = option.selected,
                            onClick = {
                                onSelectTrack(option.group, option.trackIndex)
                                onDismiss()
                            }
                        )
                    }
                }
                Spacer(Modifier.height(10.dp))
                HorizontalDivider()
                Spacer(Modifier.height(10.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.Memory, contentDescription = null, modifier = Modifier.size(18.dp), tint = MaterialTheme.colorScheme.secondary)
                    Spacer(Modifier.width(6.dp))
                    Text("Audio Decoder", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                }
                Spacer(Modifier.height(6.dp))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(
                        DecoderMode.AUTO to "Auto",
                        DecoderMode.FFMPEG to "FFmpeg",
                        DecoderMode.HARDWARE to "Hardware"
                    ).forEach { (mode, label) ->
                        val isCur = activeDecoderMode == mode
                        FilterChip(
                            selected = isCur,
                            onClick = { onSelectDecoderMode(mode) },
                            label = { Text(label, maxLines = 1) }
                        )
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Close") }
        }
    )
}

@Composable
fun SubtitleTrackDialog(
    tracks: List<TrackOption>,
    subtitlesDisabled: Boolean,
    onDisableSubtitles: () -> Unit,
    onSelectTrack: (TrackGroup, Int) -> Unit,
    onPickExternalSubtitle: () -> Unit,
    onOpenSubtitleSettings: () -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Icons.Rounded.Subtitles, contentDescription = null) },
        title = { Text("Subtitles", fontWeight = FontWeight.Bold) },
        text = {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = if (subtitlesDisabled) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHighest,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable {
                            onDisableSubtitles()
                            onDismiss()
                        }
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Icon(Icons.Rounded.ClosedCaptionDisabled, contentDescription = null, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(10.dp))
                        Text("Off (No Subtitles)", modifier = Modifier.weight(1f), fontWeight = if (subtitlesDisabled) FontWeight.Bold else FontWeight.Normal)
                        if (subtitlesDisabled) Icon(Icons.Rounded.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                    }
                }
                Spacer(Modifier.height(8.dp))
                if (tracks.isEmpty()) {
                    Text(
                        "No embedded subtitles in this stream.",
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(vertical = 8.dp)
                    )
                } else {
                    tracks.forEach { option ->
                        SelectableDialogRow(
                            title = option.title,
                            subtitle = option.subtitle,
                            selected = !subtitlesDisabled && option.selected,
                            onClick = {
                                onSelectTrack(option.group, option.trackIndex)
                                onDismiss()
                            }
                        )
                    }
                }
                Spacer(Modifier.height(8.dp))
                HorizontalDivider()
                Spacer(Modifier.height(8.dp))
                Button(
                    onClick = {
                        onDismiss()
                        onPickExternalSubtitle()
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Rounded.FileOpen, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Load Subtitle File (.srt / .ass / .vtt)")
                }
                Spacer(Modifier.height(6.dp))
                OutlinedButton(
                    onClick = {
                        onDismiss()
                        onOpenSubtitleSettings()
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Rounded.Tune, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Subtitle Appearance, Size & Position")
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Close") }
        }
    )
}

@Composable
fun AspectRatioDialog(
    currentMode: AspectMode,
    onSelect: (AspectMode) -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Icons.Rounded.AspectRatio, contentDescription = null) },
        title = { Text("Aspect Ratio", fontWeight = FontWeight.Bold) },
        text = {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                AspectMode.entries.forEach { mode ->
                    SelectableDialogRow(
                        title = mode.label,
                        subtitle = null,
                        selected = mode == currentMode,
                        onClick = {
                            onSelect(mode)
                            onDismiss()
                        }
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Close") }
        }
    )
}

@Composable
fun PlaybackSpeedDialog(
    currentSpeed: Float,
    onSelect: (Float) -> Unit,
    onDismiss: () -> Unit
) {
    val speeds = listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 1.75f, 2.0f)
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Icons.Rounded.Speed, contentDescription = null) },
        title = { Text("Playback Speed", fontWeight = FontWeight.Bold) },
        text = {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                speeds.forEach { speed ->
                    val label = if (speed == 1.0f) "1.0x (Normal)" else "${speed}x"
                    SelectableDialogRow(
                        title = label,
                        subtitle = null,
                        selected = speed == currentSpeed,
                        onClick = {
                            onSelect(speed)
                            onDismiss()
                        }
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Close") }
        }
    )
}

@Composable
fun StreamInfoDialog(
    stats: StreamStats,
    videoFormatLabel: String?,
    isLocalFile: Boolean,
    onOpenExternal: () -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(Icons.Rounded.Info, contentDescription = null) },
        title = { Text("Stream Diagnostics", fontWeight = FontWeight.Bold) },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                InfoRow("Container", stats.containerFormat.label)
                videoFormatLabel?.let { InfoRow("Video", it) }
                if (!isLocalFile) {
                    InfoRow(
                        "Endpoint Mode",
                        if (stats.supportsRange) "HTTP 206 Partial Content (Seekable)"
                        else "HTTP 200 Sequential Stream (No-Range Proxy)"
                    )
                    InfoRow(
                        "Total Size",
                        if (stats.totalBytes > 0) formatBytes(stats.totalBytes) else "Chunked / Unknown"
                    )
                    InfoRow(
                        "Temp Buffer",
                        "${formatBytes(stats.bufferedBytes)} (cacheDir • auto-deleted)"
                    )
                    InfoRow("Network Speed", "${formatBytes(stats.speedBytesPerSec)}/s")
                    Text(
                        text = stats.resolvedUrl,
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = FontFamily.Monospace,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis
                    )
                } else {
                    InfoRow("Source", "Local device / content URI")
                }
                Spacer(Modifier.height(4.dp))
                OutlinedButton(
                    onClick = {
                        onDismiss()
                        onOpenExternal()
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Open via Local Bridge in External App")
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("Close") }
        }
    )
}

@Composable
private fun SelectableDialogRow(
    title: String,
    subtitle: String?,
    selected: Boolean,
    onClick: () -> Unit
) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(14.dp),
        color = if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent,
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 2.dp)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = title,
                    fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                    color = if (selected) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurface
                )
                if (!subtitle.isNullOrBlank()) {
                    Text(
                        text = subtitle,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
            if (selected) {
                Icon(Icons.Rounded.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
            }
        }
    }
}

@Composable
private fun InfoRow(label: String, value: String) {
    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(12.dp))
        Text(value, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold)
    }
}

fun formatDurationMs(ms: Long): String {
    if (ms <= 0L) return "00:00"
    val totalSecs = ms / 1000L
    val s = totalSecs % 60
    val m = (totalSecs / 60) % 60
    val h = totalSecs / 3600
    return if (h > 0) String.format(Locale.US, "%02d:%02d:%02d", h, m, s)
    else String.format(Locale.US, "%02d:%02d", m, s)
}

fun formatBytes(bytes: Long): String {
    if (bytes <= 0L) return "0 B"
    val units = arrayOf("B", "KB", "MB", "GB", "TB")
    var value = bytes.toDouble()
    var idx = 0
    while (value >= 1024.0 && idx < units.lastIndex) {
        value /= 1024.0
        idx++
    }
    return if (idx == 0) "$bytes B" else String.format(Locale.US, "%.1f %s", value, units[idx])
}
