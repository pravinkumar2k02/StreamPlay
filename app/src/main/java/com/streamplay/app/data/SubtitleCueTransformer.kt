package com.streamplay.app.data

import android.text.Layout
import androidx.annotation.OptIn
import androidx.media3.common.text.Cue
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.CaptionStyleCompat
import androidx.media3.ui.SubtitleView
import kotlin.math.roundToInt

/**
 * Pure subtitle styling & positioning helper for Media3 [SubtitleView] and [Cue] lists.
 * Handles transparent/semi-transparent backgrounds, font scaling, horizontal/vertical placement,
 * edge readability, and non-overlapping staggering when multiple cues appear together.
 */
@OptIn(UnstableApi::class)
object SubtitleCueTransformer {

    private const val COLOR_TRANSPARENT = 0x00000000
    private const val COLOR_BLACK = 0xFF000000.toInt()
    const val DEFAULT_TEXT_SIZE_SP = 18f

    fun buildCaptionStyle(settings: SubtitleSettings): CaptionStyleCompat {
        val clamped = settings.clamped()
        val bgAlpha = (clamped.backgroundOpacity * 255f).roundToInt().coerceIn(0, 255)
        val bgColor = if (bgAlpha == 0) COLOR_TRANSPARENT else (bgAlpha shl 24)
        val edgeType = when (clamped.edgeStyle) {
            SubtitleEdgeStyle.OUTLINE -> CaptionStyleCompat.EDGE_TYPE_OUTLINE
            SubtitleEdgeStyle.DROP_SHADOW -> CaptionStyleCompat.EDGE_TYPE_DROP_SHADOW
            SubtitleEdgeStyle.NONE -> CaptionStyleCompat.EDGE_TYPE_NONE
        }
        return CaptionStyleCompat(
            clamped.textColor.argb,
            bgColor,
            COLOR_TRANSPARENT,
            edgeType,
            COLOR_BLACK,
            null
        )
    }

    fun computeFractionalTextSize(settings: SubtitleSettings): Float =
        SubtitleView.DEFAULT_TEXT_SIZE_FRACTION * settings.clamped().textSizeScale

    /**
     * Device-independent SP size so subtitles stay consistent across portrait and landscape
     * instead of inflating to >2x height in tall portrait mode.
     */
    fun computeTextSizeSp(settings: SubtitleSettings): Float =
        DEFAULT_TEXT_SIZE_SP * settings.clamped().textSizeScale

    fun isFullFrameCueMetrics(size: Float, bitmapHeight: Float): Boolean =
        size >= 0.90f && bitmapHeight >= 0.90f

    fun hasFullFrameBitmap(cues: List<Cue>): Boolean =
        cues.any { it.bitmap != null && isFullFrameCueMetrics(it.size, it.bitmapHeight) }

    fun applyToCues(cues: List<Cue>, settings: SubtitleSettings): List<Cue> {
        if (cues.isEmpty()) return cues
        val clamped = settings.clamped()
        val v = clamped.verticalPosition
        val h = clamped.horizontalPosition

        val lineAnchor = when {
            v < 0.30f -> Cue.ANCHOR_TYPE_START
            v > 0.70f -> Cue.ANCHOR_TYPE_END
            else -> Cue.ANCHOR_TYPE_MIDDLE
        }

        val (posAnchor, textAlign, maxWidth) = when {
            h < 0.35f -> Triple(
                Cue.ANCHOR_TYPE_START,
                Layout.Alignment.ALIGN_NORMAL,
                (0.95f - h).coerceIn(0.30f, 0.90f)
            )
            h > 0.65f -> Triple(
                Cue.ANCHOR_TYPE_END,
                Layout.Alignment.ALIGN_OPPOSITE,
                (h - 0.05f).coerceIn(0.30f, 0.90f)
            )
            else -> Triple(
                Cue.ANCHOR_TYPE_MIDDLE,
                Layout.Alignment.ALIGN_CENTER,
                minOf(0.90f, 2f * minOf(h - 0.04f, 0.96f - h)).coerceIn(0.30f, 0.90f)
            )
        }

        val textCount = cues.count { it.bitmap == null }
        var textIdx = 0

        return cues.map { cue ->
            if (cue.bitmap != null) {
                // Full-frame libass bitmaps are translated at the SubtitleView layer;
                // small bitmap cues (e.g. PGS/VobSub) can be repositioned directly.
                if (isFullFrameCueMetrics(cue.size, cue.bitmapHeight)) {
                    cue
                } else {
                    cue.buildUpon()
                        .setLine(v, Cue.LINE_TYPE_FRACTION)
                        .setLineAnchor(lineAnchor)
                        .setPosition(h)
                        .setPositionAnchor(posAnchor)
                        .clearWindowColor()
                        .build()
                }
            } else {
                // Stagger multiple concurrent text cues cleanly so lines don't overlap
                val lineOffset = if (textCount <= 1) 0f else {
                    val step = 0.06f * (textCount - 1 - textIdx)
                    if (v > 0.50f) -step else step
                }
                textIdx++
                val adjustedLine = (v + lineOffset).coerceIn(0.05f, 0.95f)

                cue.buildUpon()
                    .setLine(adjustedLine, Cue.LINE_TYPE_FRACTION)
                    .setLineAnchor(lineAnchor)
                    .setPosition(h)
                    .setPositionAnchor(posAnchor)
                    .setSize(maxWidth)
                    .setTextAlignment(textAlign)
                    .setMultiRowAlignment(textAlign)
                    .clearWindowColor()
                    .build()
            }
        }
    }
}
