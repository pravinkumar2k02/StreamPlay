package com.streamplay.app.ui.player

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamplay.app.ui.theme.Brand

/** The timeline: what has played in the brand gradient, what is buffered behind it, and a thumb. */
@Composable
fun SeekBar(
    positionMs: Long,
    bufferedMs: Long,
    durationMs: Long,
    onSeek: (Long) -> Unit,
    modifier: Modifier = Modifier
) {
    val max = maxOf(1L, durationMs)
    val position = positionMs.coerceIn(0L, max)
    val seek by rememberUpdatedState(onSeek)
    val length by rememberUpdatedState(max)
    val inset = 9.dp

    Canvas(
        modifier = modifier
            .height(32.dp)
            .semantics {
                contentDescription = "Seek bar"
                progressBarRangeInfo = ProgressBarRangeInfo(position.toFloat(), 0f..max.toFloat())
                setProgress { target ->
                    seek(target.toLong().coerceIn(0L, length))
                    true
                }
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    fun moveTo(x: Float) {
                        val edge = inset.toPx()
                        val fraction = ((x - edge) / (size.width - 2 * edge)).coerceIn(0f, 1f)
                        seek((fraction.toDouble() * length).toLong())
                    }
                    moveTo(down.position.x)
                    drag(down.id) { change ->
                        change.consume()
                        moveTo(change.position.x)
                    }
                }
            }
    ) {
        val edge = inset.toPx()
        val track = size.width - 2 * edge
        val thickness = 4.dp.toPx()
        val top = center.y - thickness / 2
        val radius = CornerRadius(thickness / 2)
        fun bar(until: Long, brush: Brush) {
            val width = track * (until.coerceIn(0L, max).toFloat() / max.toFloat())
            drawRoundRect(brush, Offset(edge, top), Size(width, thickness), radius)
        }

        drawRoundRect(Color.White.copy(alpha = 0.22f), Offset(edge, top), Size(track, thickness), radius)
        bar(bufferedMs, Brush.linearGradient(listOf(Color.White.copy(alpha = 0.42f), Color.White.copy(alpha = 0.42f))))
        bar(
            position,
            Brush.horizontalGradient(listOf(Brand.Amber, Brand.Coral, Brand.Violet), startX = edge, endX = edge + track)
        )

        val thumb = Offset(edge + track * (position.toFloat() / max.toFloat()), center.y)
        drawCircle(Brand.Coral.copy(alpha = 0.35f), radius = 9.dp.toPx(), center = thumb)
        drawCircle(Color.White, radius = 6.dp.toPx(), center = thumb)
    }
}

/** The large round button in the middle of the picture. */
@Composable
fun PlayButton(
    onClick: () -> Unit,
    size: Dp,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit
) {
    Box(
        modifier = modifier
            .size(size)
            .clip(CircleShape)
            .background(Brand.action)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        content()
    }
}

/** A translucent round button for skipping. */
@Composable
fun GlassButton(
    icon: ImageVector,
    description: String,
    size: Dp,
    iconSize: Dp,
    onClick: () -> Unit
) {
    Surface(
        onClick = onClick,
        shape = CircleShape,
        color = Color.Black.copy(alpha = 0.45f),
        border = BorderStroke(1.dp, Color.White.copy(alpha = 0.20f))
    ) {
        Box(modifier = Modifier.size(size), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = description, tint = Color.White, modifier = Modifier.size(iconSize))
        }
    }
}

/** One entry of the bar under the timeline: an icon with its name below. */
@Composable
fun ToolbarAction(
    icon: ImageVector,
    label: String,
    modifier: Modifier = Modifier,
    onClick: () -> Unit
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 2.dp, vertical = 8.dp)
            .fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        Icon(icon, contentDescription = null, tint = Color.White, modifier = Modifier.size(21.dp))
        Spacer(Modifier.height(4.dp))
        Text(
            label,
            color = Color.White.copy(alpha = 0.88f),
            style = MaterialTheme.typography.labelSmall,
            fontSize = 10.5.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}
