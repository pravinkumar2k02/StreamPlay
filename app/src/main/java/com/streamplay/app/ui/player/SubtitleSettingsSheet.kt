package com.streamplay.app.ui.player

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.OpenWith
import androidx.compose.material.icons.rounded.RestartAlt
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.streamplay.app.data.SubtitleEdgeStyle
import com.streamplay.app.data.SubtitleSettings
import com.streamplay.app.data.SubtitleTextColor
import kotlin.math.roundToInt

@kotlin.OptIn(ExperimentalLayoutApi::class)
@Composable
fun SubtitleSettingsDialog(
    settings: SubtitleSettings,
    onUpdateSettings: (SubtitleSettings) -> Unit,
    onEnterDragPositionMode: () -> Unit,
    onResetDefaults: () -> Unit,
    onDismiss: () -> Unit
) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = MaterialTheme.colorScheme.surface,
            tonalElevation = 6.dp,
            modifier = Modifier
                .fillMaxWidth(0.94f)
                .widthIn(max = 520.dp)
                .heightIn(max = 660.dp)
        ) {
            Column(modifier = Modifier.padding(18.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(Icons.Rounded.Tune, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                    Spacer(Modifier.width(10.dp))
                    Text(
                        "Subtitle Appearance & Position",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.weight(1f)
                    )
                    IconButton(onClick = onDismiss, modifier = Modifier.size(34.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close")
                    }
                }
                Spacer(Modifier.height(10.dp))
                Column(
                    modifier = Modifier
                        .weight(1f, fill = false)
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                // Live visual preview over a simulated movie scene gradient
                SubtitleLivePreviewBox(settings = settings)

                // Interactive drag-to-place button
                Button(
                    onClick = {
                        onDismiss()
                        onEnterDragPositionMode()
                    },
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Rounded.OpenWith, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Move / Drag Subtitles on Video")
                }

                // Background Transparency / Opacity
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    val bgPct = (settings.backgroundOpacity * 100f).roundToInt()
                    val bgLabel = if (bgPct == 0) "0% (Transparent)" else "$bgPct%"
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("Background Opacity", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                        Text(bgLabel, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
                    }
                    Slider(
                        value = settings.backgroundOpacity,
                        onValueChange = { onUpdateSettings(settings.copy(backgroundOpacity = it)) },
                        valueRange = 0f..0.90f
                    )
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf(
                            0f to "Transparent",
                            0.25f to "25%",
                            0.50f to "50%",
                            0.80f to "80%"
                        ).forEach { (opacity, label) ->
                            val selected = kotlin.math.abs(settings.backgroundOpacity - opacity) < 0.04f
                            FilterChip(
                                selected = selected,
                                onClick = { onUpdateSettings(settings.copy(backgroundOpacity = opacity)) },
                                label = { Text(label) }
                            )
                        }
                    }
                }

                HorizontalDivider()

                // Subtitle Size
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    val sizePct = (settings.textSizeScale * 100f).roundToInt()
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("Subtitle Size", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                        Text("$sizePct%", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
                    }
                    Slider(
                        value = settings.textSizeScale,
                        onValueChange = { onUpdateSettings(settings.copy(textSizeScale = it)) },
                        valueRange = 0.60f..2.00f
                    )
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf(
                            0.75f to "Small",
                            1.0f to "Normal",
                            1.35f to "Large",
                            1.70f to "Huge"
                        ).forEach { (scale, label) ->
                            val selected = kotlin.math.abs(settings.textSizeScale - scale) < 0.06f
                            FilterChip(
                                selected = selected,
                                onClick = { onUpdateSettings(settings.copy(textSizeScale = scale)) },
                                label = { Text(label) }
                            )
                        }
                    }
                }

                HorizontalDivider()

                // Vertical & Horizontal Location Sliders + Presets
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    val vPct = (settings.verticalPosition * 100f).roundToInt()
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("Vertical Position", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                        Text("$vPct% (Top → Bottom)", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
                    }
                    Slider(
                        value = settings.verticalPosition,
                        onValueChange = { onUpdateSettings(settings.copy(verticalPosition = it)) },
                        valueRange = 0.06f..0.95f
                    )
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf(
                            0.10f to "Top",
                            0.50f to "Center",
                            0.78f to "Lower",
                            0.90f to "Bottom"
                        ).forEach { (pos, label) ->
                            val selected = kotlin.math.abs(settings.verticalPosition - pos) < 0.04f
                            FilterChip(
                                selected = selected,
                                onClick = { onUpdateSettings(settings.copy(verticalPosition = pos)) },
                                label = { Text(label) }
                            )
                        }
                    }

                    Spacer(Modifier.height(4.dp))
                    val hPct = (settings.horizontalPosition * 100f).roundToInt()
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("Horizontal Position", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                        Text("$hPct% (Left → Right)", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
                    }
                    Slider(
                        value = settings.horizontalPosition,
                        onValueChange = { onUpdateSettings(settings.copy(horizontalPosition = it)) },
                        valueRange = 0.10f..0.90f
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf(
                            0.14f to "Left",
                            0.50f to "Center",
                            0.86f to "Right"
                        ).forEach { (pos, label) ->
                            val selected = kotlin.math.abs(settings.horizontalPosition - pos) < 0.05f
                            FilterChip(
                                selected = selected,
                                onClick = { onUpdateSettings(settings.copy(horizontalPosition = pos)) },
                                label = { Text(label) }
                            )
                        }
                    }
                }

                HorizontalDivider()

                // Text Color & Edge Style
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("Text Color & Outline", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        SubtitleTextColor.entries.forEach { colorOpt ->
                            val selected = settings.textColor == colorOpt
                            Surface(
                                shape = RoundedCornerShape(8.dp),
                                color = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                                modifier = Modifier
                                    .weight(1f)
                                    .clickable { onUpdateSettings(settings.copy(textColor = colorOpt)) }
                                    .border(
                                        width = if (selected) 1.5.dp else 0.dp,
                                        color = if (selected) MaterialTheme.colorScheme.primary else Color.Transparent,
                                        shape = RoundedCornerShape(8.dp)
                                    )
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 8.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.Center
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(12.dp)
                                            .clip(RoundedCornerShape(6.dp))
                                            .background(Color(colorOpt.argb))
                                    )
                                    Spacer(Modifier.width(4.dp))
                                    Text(colorOpt.label, fontSize = 11.sp, maxLines = 1)
                                }
                            }
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        SubtitleEdgeStyle.entries.forEach { styleOpt ->
                            FilterChip(
                                selected = settings.edgeStyle == styleOpt,
                                onClick = { onUpdateSettings(settings.copy(edgeStyle = styleOpt)) },
                                label = { Text(styleOpt.label) }
                            )
                        }
                    }
                }

                HorizontalDivider()

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Original ASS/SSA styling (libass)", style = MaterialTheme.typography.bodyMedium)
                        Text(
                            "Off lets you customize background, size, and position on ASS tracks",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = settings.useLibassForAss,
                        onCheckedChange = { onUpdateSettings(settings.copy(useLibassForAss = it)) }
                    )
                }
            }
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    TextButton(onClick = onResetDefaults) {
                        Icon(Icons.Rounded.RestartAlt, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Reset")
                    }
                    Button(onClick = onDismiss) {
                        Text("Done")
                    }
                }
            }
        }
    }
}

@Composable
private fun SubtitleLivePreviewBox(settings: SubtitleSettings) {
    val bgColor = Color.Black.copy(alpha = settings.backgroundOpacity.coerceIn(0f, 0.95f))
    val textColor = Color(settings.textColor.argb)
    val shadow = when (settings.edgeStyle) {
        SubtitleEdgeStyle.OUTLINE -> Shadow(Color.Black, Offset(0f, 0f), 6f)
        SubtitleEdgeStyle.DROP_SHADOW -> Shadow(Color.Black, Offset(2f, 2f), 4f)
        SubtitleEdgeStyle.NONE -> null
    }
    val align = when {
        settings.horizontalPosition < 0.35f -> Alignment.Start
        settings.horizontalPosition > 0.65f -> Alignment.End
        else -> Alignment.CenterHorizontally
    }
    val vertBias = when {
        settings.verticalPosition < 0.32f -> Alignment.Top
        settings.verticalPosition > 0.68f -> Alignment.Bottom
        else -> Alignment.CenterVertically
    }
    val boxAlign = when {
        vertBias == Alignment.Top && align == Alignment.Start -> Alignment.TopStart
        vertBias == Alignment.Top && align == Alignment.End -> Alignment.TopEnd
        vertBias == Alignment.Top -> Alignment.TopCenter
        vertBias == Alignment.Bottom && align == Alignment.Start -> Alignment.BottomStart
        vertBias == Alignment.Bottom && align == Alignment.End -> Alignment.BottomEnd
        vertBias == Alignment.Bottom -> Alignment.BottomCenter
        align == Alignment.Start -> Alignment.CenterStart
        align == Alignment.End -> Alignment.CenterEnd
        else -> Alignment.Center
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(92.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(
                Brush.linearGradient(
                    listOf(Color(0xFF1D3557), Color(0xFF457B9D), Color(0xFF1A2234))
                )
            )
            .padding(10.dp)
    ) {
        Box(
            modifier = Modifier
                .align(boxAlign)
                .clip(RoundedCornerShape(6.dp))
                .background(bgColor)
                .padding(horizontal = 8.dp, vertical = 3.dp)
        ) {
            Text(
                text = "Sample subtitle preview",
                color = textColor,
                fontSize = (13f * settings.textSizeScale).coerceIn(9f, 24f).sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
                style = TextStyle(shadow = shadow)
            )
        }
    }
}
