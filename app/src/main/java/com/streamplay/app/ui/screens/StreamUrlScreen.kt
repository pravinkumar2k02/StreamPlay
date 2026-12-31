package com.streamplay.app.ui.screens

import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Clear
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.TravelExplore
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamplay.app.data.RecentStream
import com.streamplay.app.stream.StreamRequest
import com.streamplay.app.ui.player.formatDurationMs
import com.streamplay.app.ui.theme.Brand
import com.streamplay.app.ui.theme.GradientButton
import com.streamplay.app.ui.theme.IconTile
import com.streamplay.app.ui.theme.SectionCard

@Composable
fun StreamUrlScreen(
    urlInput: String,
    onUrlChange: (String) -> Unit,
    recentStreams: List<RecentStream>,
    onStreamRequest: (StreamRequest, Long) -> Unit,
    onPickLocalVideo: () -> Unit,
    onRemoveRecent: (String) -> Unit,
    onExtractUrlFromText: (String?) -> String?
) {
    val context = LocalContext.current
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager

    var showHeaders by rememberSaveable { mutableStateOf(false) }
    var authHeader by rememberSaveable { mutableStateOf("") }
    var cookieHeader by rememberSaveable { mutableStateOf("") }
    var refererHeader by rememberSaveable { mutableStateOf("") }
    var userAgentHeader by rememberSaveable { mutableStateOf(StreamRequest.DEFAULT_USER_AGENT) }
    var allowInsecureTls by rememberSaveable { mutableStateOf(false) }
    var urlError by rememberSaveable { mutableStateOf<String?>(null) }

    fun submitUrl() {
        val candidate = onExtractUrlFromText(urlInput) ?: urlInput.trim()
        if (!candidate.startsWith("http://", ignoreCase = true) &&
            !candidate.startsWith("https://", ignoreCase = true)
        ) {
            urlError = "Enter a valid http:// or https:// download/video URL"
            return
        }
        urlError = null
        onStreamRequest(
            StreamRequest(
                url = candidate,
                userAgent = userAgentHeader.ifBlank { StreamRequest.DEFAULT_USER_AGENT },
                cookie = cookieHeader.trim().takeIf { it.isNotEmpty() },
                authorization = authHeader.trim().takeIf { it.isNotEmpty() },
                referer = refererHeader.trim().takeIf { it.isNotEmpty() },
                allowInsecureTls = allowInsecureTls
            ),
            0L
        )
    }

    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        LazyColumn(
            modifier = Modifier.widthIn(max = 640.dp).fillMaxSize(),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 6.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            item {
                Column(modifier = Modifier.padding(horizontal = 2.dp)) {
                    Text(
                        text = buildAnnotatedString {
                            append("Play any\n")
                            withStyle(SpanStyle(brush = Brand.gradient)) { append("download link") }
                        },
                        style = MaterialTheme.typography.headlineLarge,
                        fontWeight = FontWeight.ExtraBold,
                        lineHeight = 38.sp
                    )
                    Spacer(Modifier.height(8.dp))
                    Text(
                        "MKV and MP4 start right away. Nothing is saved to your phone.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }

            item {
                SectionCard {
                    OutlinedTextField(
                        value = urlInput,
                        onValueChange = {
                            onUrlChange(it)
                            urlError = null
                        },
                        label = { Text("Download or video URL") },
                        placeholder = { Text("https://example.com/download?id=movie", maxLines = 1) },
                        leadingIcon = {
                            Icon(Icons.Rounded.Link, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                        },
                        trailingIcon = {
                            Row(
                                modifier = Modifier.padding(end = 6.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                if (urlInput.isNotEmpty()) {
                                    IconButton(
                                        onClick = {
                                            onUrlChange("")
                                            urlError = null
                                        },
                                        modifier = Modifier.size(36.dp)
                                    ) {
                                        Icon(Icons.Rounded.Clear, contentDescription = "Clear URL", modifier = Modifier.size(18.dp))
                                    }
                                }
                                IconButton(
                                    onClick = {
                                        val pasted = clipboard?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString()
                                        val extracted = onExtractUrlFromText(pasted) ?: pasted?.trim().orEmpty()
                                        if (extracted.isNotEmpty()) {
                                            onUrlChange(extracted)
                                            urlError = null
                                        }
                                    },
                                    modifier = Modifier.size(36.dp)
                                ) {
                                    Icon(Icons.Rounded.ContentPaste, contentDescription = "Paste URL", modifier = Modifier.size(18.dp))
                                }
                            }
                        },
                        isError = urlError != null,
                        supportingText = urlError?.let { msg -> { Text(msg) } },
                        singleLine = true,
                        shape = MaterialTheme.shapes.medium,
                        colors = OutlinedTextFieldDefaults.colors(
                            unfocusedBorderColor = MaterialTheme.colorScheme.outlineVariant,
                            unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainer,
                            focusedContainerColor = MaterialTheme.colorScheme.surfaceContainer
                        ),
                        keyboardOptions = KeyboardOptions(
                            keyboardType = KeyboardType.Uri,
                            imeAction = ImeAction.Go
                        ),
                        keyboardActions = KeyboardActions(onGo = { submitUrl() }),
                        modifier = Modifier.fillMaxWidth()
                    )

                    GradientButton(onClick = { submitUrl() }, modifier = Modifier.fillMaxWidth()) {
                        Icon(Icons.Rounded.PlayArrow, contentDescription = null)
                        Spacer(Modifier.width(8.dp))
                        Text("Stream now")
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        SecondaryAction(
                            icon = Icons.Rounded.FolderOpen,
                            label = "Local file",
                            modifier = Modifier.weight(1f),
                            onClick = onPickLocalVideo
                        )
                        SecondaryAction(
                            icon = Icons.Rounded.Tune,
                            label = "Headers",
                            trailing = if (showHeaders) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                            modifier = Modifier.weight(1f),
                            onClick = { showHeaders = !showHeaders }
                        )
                    }

                    AnimatedVisibility(visible = showHeaders) {
                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text(
                                "Headers, cookies and sign-in (optional)",
                                style = MaterialTheme.typography.labelLarge,
                                color = MaterialTheme.colorScheme.secondary
                            )
                            HeaderField("Authorization (e.g. Bearer ...)", authHeader) { authHeader = it }
                            HeaderField("Cookie", cookieHeader) { cookieHeader = it }
                            HeaderField("Referer", refererHeader) { refererHeader = it }
                            HeaderField("User-Agent", userAgentHeader) { userAgentHeader = it }
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                TextButton(onClick = { userAgentHeader = StreamRequest.DEFAULT_USER_AGENT }) {
                                    Text("Chrome UA")
                                }
                                TextButton(onClick = { userAgentHeader = "VLC/3.0.21 LibVLC/3.0.21" }) {
                                    Text("VLC UA")
                                }
                            }
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text("Allow self-signed HTTPS", style = MaterialTheme.typography.bodyMedium)
                                    Text(
                                        "Enable only for trusted LAN / home servers",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant
                                    )
                                }
                                Switch(checked = allowInsecureTls, onCheckedChange = { allowInsecureTls = it })
                            }
                        }
                    }
                }
            }

            item {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(top = 8.dp, start = 2.dp, end = 2.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        "Recent streams",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.weight(1f)
                    )
                    if (recentStreams.isNotEmpty()) {
                        Text(
                            "${recentStreams.size}",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                }
            }

            if (recentStreams.isEmpty()) {
                item {
                    SectionCard {
                        Text(
                            "Nothing here yet",
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.Bold
                        )
                        Hint(Icons.Rounded.Link, "Paste any download link above")
                        Hint(Icons.Rounded.Share, "Share a link from Chrome or Telegram")
                        Hint(Icons.Rounded.TravelExplore, "Tap a download button in Web Catcher")
                    }
                }
            } else {
                items(recentStreams, key = { it.id }) { item ->
                    RecentStreamCard(
                        item = item,
                        onPlay = { resume ->
                            onStreamRequest(item.request, if (resume) item.lastPositionMs else 0L)
                        },
                        onDelete = { onRemoveRecent(item.id) }
                    )
                }
            }
        }
    }
}

@Composable
private fun SecondaryAction(
    icon: ImageVector,
    label: String,
    modifier: Modifier = Modifier,
    trailing: ImageVector? = null,
    onClick: () -> Unit
) {
    FilledTonalButton(
        onClick = onClick,
        contentPadding = PaddingValues(horizontal = 12.dp),
        modifier = modifier.heightIn(min = 46.dp)
    ) {
        Icon(icon, contentDescription = null, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(8.dp))
        Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (trailing != null) {
            Spacer(Modifier.width(4.dp))
            Icon(trailing, contentDescription = null, modifier = Modifier.size(18.dp))
        }
    }
}

@Composable
private fun HeaderField(label: String, value: String, onValueChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        singleLine = true,
        shape = MaterialTheme.shapes.small,
        modifier = Modifier.fillMaxWidth()
    )
}

@Composable
private fun Hint(icon: ImageVector, text: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            modifier = Modifier
                .size(34.dp)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.secondaryContainer),
            contentAlignment = Alignment.Center
        ) {
            Icon(
                icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSecondaryContainer,
                modifier = Modifier.size(18.dp)
            )
        }
        Spacer(Modifier.width(12.dp))
        Text(text, style = MaterialTheme.typography.bodyMedium)
    }
}

private val TileBrushes = listOf(
    Brush.linearGradient(listOf(Color(0xFFFF8A3D), Color(0xFFF4406C))),
    Brush.linearGradient(listOf(Color(0xFFF4406C), Color(0xFF9340E8))),
    Brush.linearGradient(listOf(Color(0xFF9340E8), Color(0xFF4F63F0))),
    Brush.linearGradient(listOf(Color(0xFF3F74F2), Color(0xFF16B4D6)))
)

@kotlin.OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RecentStreamCard(
    item: RecentStream,
    onPlay: (resume: Boolean) -> Unit,
    onDelete: () -> Unit
) {
    Surface(
        onClick = { onPlay(true) },
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            val resumable = item.lastPositionMs > 2_000L && item.durationMs > 0L
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clip(RoundedCornerShape(15.dp))
                        .background(TileBrushes[item.id.hashCode().mod(TileBrushes.size)]),
                    contentAlignment = Alignment.Center
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(Icons.Rounded.PlayArrow, contentDescription = null, tint = Color.White)
                        Text(
                            text = item.containerLabel.take(7),
                            style = MaterialTheme.typography.labelSmall,
                            fontWeight = FontWeight.Bold,
                            color = Color.White,
                            maxLines = 1
                        )
                    }
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = item.displayTitle,
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = item.request.url,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                IconButton(onClick = onDelete, modifier = Modifier.size(36.dp)) {
                    Icon(
                        Icons.Rounded.DeleteOutline,
                        contentDescription = "Remove",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(19.dp)
                    )
                }
            }

            if (resumable) {
                val fraction = (item.lastPositionMs.toFloat() / item.durationMs.toFloat()).coerceIn(0f, 1f)
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(5.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(fraction)
                            .fillMaxHeight()
                            .clip(CircleShape)
                            .background(Brand.gradient)
                    )
                }
                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Text(
                        text = "${formatDurationMs(item.lastPositionMs)} / ${formatDurationMs(item.durationMs)}",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.align(Alignment.CenterVertically)
                    )
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        TextButton(onClick = { onPlay(false) }) {
                            Text("Start over", maxLines = 1)
                        }
                        GradientButton(
                            onClick = { onPlay(true) },
                            minHeight = 36.dp,
                            contentPadding = PaddingValues(horizontal = 18.dp, vertical = 4.dp)
                        ) {
                            Text("Resume", maxLines = 1)
                        }
                    }
                }
            }
        }
    }
}
