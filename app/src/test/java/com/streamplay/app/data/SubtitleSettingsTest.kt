package com.streamplay.app.data

import android.text.Layout
import androidx.media3.common.text.Cue
import androidx.media3.ui.CaptionStyleCompat
import androidx.media3.ui.SubtitleView
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SubtitleSettingsTest {

    @Test
    fun defaultsUseTransparentBackgroundWithOutline() {
        val defaults = SubtitleSettings()
        val style = SubtitleCueTransformer.buildCaptionStyle(defaults)

        assertEquals(0f, defaults.backgroundOpacity, 0.0001f)
        assertEquals(0x00000000, style.backgroundColor)
        assertEquals(0x00000000, style.windowColor)
        assertEquals(CaptionStyleCompat.EDGE_TYPE_OUTLINE, style.edgeType)
        assertEquals(0xFFFFFFFF.toInt(), style.foregroundColor)
    }

    @Test
    fun semiOpaqueBackgroundComputesExpectedAlpha() {
        val settings = SubtitleSettings(
            backgroundOpacity = 0.50f,
            textColor = SubtitleTextColor.YELLOW,
            edgeStyle = SubtitleEdgeStyle.DROP_SHADOW
        )
        val style = SubtitleCueTransformer.buildCaptionStyle(settings)

        assertEquals(128, (style.backgroundColor ushr 24) and 0xFF)
        assertEquals(0, style.backgroundColor and 0x00FFFFFF)
        assertEquals(0xFFFFEB3B.toInt(), style.foregroundColor)
        assertEquals(CaptionStyleCompat.EDGE_TYPE_DROP_SHADOW, style.edgeType)
    }

    @Test
    fun fractionalTextSizeScalesProportionallyAndClampsBounds() {
        val small = SubtitleSettings(textSizeScale = 0.10f) // clamps to 0.60f
        val large = SubtitleSettings(textSizeScale = 4.00f) // clamps to 2.00f

        assertEquals(
            SubtitleView.DEFAULT_TEXT_SIZE_FRACTION * 0.60f,
            SubtitleCueTransformer.computeFractionalTextSize(small),
            0.0001f
        )
        assertEquals(
            SubtitleView.DEFAULT_TEXT_SIZE_FRACTION * 2.00f,
            SubtitleCueTransformer.computeFractionalTextSize(large),
            0.0001f
        )
        assertEquals(
            SubtitleCueTransformer.DEFAULT_TEXT_SIZE_SP * 0.60f,
            SubtitleCueTransformer.computeTextSizeSp(small),
            0.0001f
        )
        assertEquals(
            SubtitleCueTransformer.DEFAULT_TEXT_SIZE_SP * 2.00f,
            SubtitleCueTransformer.computeTextSizeSp(large),
            0.0001f
        )
    }

    @Test
    fun cueTransformerMovesTextCueToTopLeftCenterAndBottomRightWithCorrectAnchors() {
        val raw = listOf(Cue.Builder().setText("Hello world").build())

        val topLeft = SubtitleCueTransformer.applyToCues(
            raw,
            SubtitleSettings(verticalPosition = 0.10f, horizontalPosition = 0.15f)
        ).single()
        assertEquals(0.10f, topLeft.line, 0.001f)
        assertEquals(Cue.LINE_TYPE_FRACTION, topLeft.lineType)
        assertEquals(Cue.ANCHOR_TYPE_START, topLeft.lineAnchor)
        assertEquals(0.15f, topLeft.position, 0.001f)
        assertEquals(Cue.ANCHOR_TYPE_START, topLeft.positionAnchor)
        assertEquals(Layout.Alignment.ALIGN_NORMAL, topLeft.textAlignment)
        assertTrue(topLeft.size <= 0.85f)

        val bottomRight = SubtitleCueTransformer.applyToCues(
            raw,
            SubtitleSettings(verticalPosition = 0.90f, horizontalPosition = 0.85f)
        ).single()
        assertEquals(0.90f, bottomRight.line, 0.001f)
        assertEquals(Cue.ANCHOR_TYPE_END, bottomRight.lineAnchor)
        assertEquals(0.85f, bottomRight.position, 0.001f)
        assertEquals(Cue.ANCHOR_TYPE_END, bottomRight.positionAnchor)
        assertEquals(Layout.Alignment.ALIGN_OPPOSITE, bottomRight.textAlignment)
        assertTrue(bottomRight.size <= 0.85f)

        val middleCenter = SubtitleCueTransformer.applyToCues(
            raw,
            SubtitleSettings(verticalPosition = 0.50f, horizontalPosition = 0.50f)
        ).single()
        assertEquals(0.50f, middleCenter.line, 0.001f)
        assertEquals(Cue.ANCHOR_TYPE_MIDDLE, middleCenter.lineAnchor)
        assertEquals(0.50f, middleCenter.position, 0.001f)
        assertEquals(Cue.ANCHOR_TYPE_MIDDLE, middleCenter.positionAnchor)
        assertEquals(Layout.Alignment.ALIGN_CENTER, middleCenter.textAlignment)
    }

    @Test
    fun concurrentCuesStaggerWithoutOverlapping() {
        val raw = listOf(
            Cue.Builder().setText("Line 1").build(),
            Cue.Builder().setText("Line 2").build()
        )
        val bottomPositioned = SubtitleCueTransformer.applyToCues(
            raw,
            SubtitleSettings(verticalPosition = 0.90f, horizontalPosition = 0.50f)
        )
        assertEquals(2, bottomPositioned.size)
        assertTrue(bottomPositioned[0].line < bottomPositioned[1].line)
        assertEquals(0.90f, bottomPositioned[1].line, 0.001f)

        val topPositioned = SubtitleCueTransformer.applyToCues(
            raw,
            SubtitleSettings(verticalPosition = 0.12f, horizontalPosition = 0.50f)
        )
        assertTrue(topPositioned[0].line > topPositioned[1].line)
        assertEquals(0.12f, topPositioned[1].line, 0.001f)
    }

    @Test
    fun detectsFullFrameLibassBitmapMetricsVsSmallBitmapMetrics() {
        assertTrue(SubtitleCueTransformer.isFullFrameCueMetrics(1.0f, 1.0f))
        assertFalse(SubtitleCueTransformer.isFullFrameCueMetrics(0.4f, 0.15f))
    }

    @Test
    fun subtitleSettingsRoundTripSerialization() {
        val json = Json { encodeDefaults = true; ignoreUnknownKeys = true }
        val original = SubtitleSettings(
            backgroundOpacity = 0.35f,
            textSizeScale = 1.45f,
            verticalPosition = 0.72f,
            horizontalPosition = 0.30f,
            textColor = SubtitleTextColor.CYAN,
            edgeStyle = SubtitleEdgeStyle.DROP_SHADOW,
            useLibassForAss = true
        )
        val encoded = json.encodeToString(original)
        val decoded = json.decodeFromString<SubtitleSettings>(encoded)
        assertEquals(original, decoded)
    }
}
