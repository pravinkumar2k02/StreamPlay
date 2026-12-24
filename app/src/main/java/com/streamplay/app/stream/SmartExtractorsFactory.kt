package com.streamplay.app.stream

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorInput
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.ExtractorsFactory
import androidx.media3.extractor.PositionHolder
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.SeekPoint
import androidx.media3.extractor.TrackOutput
import androidx.media3.extractor.mkv.MatroskaExtractor
import androidx.media3.extractor.text.DefaultSubtitleParserFactory
import androidx.media3.extractor.text.SubtitleParser

/**
 * Provides extractors tuned for download-endpoint streaming:
 * - When upstream supports HTTP Range (206), uses full Cues/moov random seeking.
 * - When upstream refuses Range (HTTP 200 sequential download), disables MKV Cues seek-to-EOF
 *   so playback begins in <1s from byte 0, while dynamically exposing [LiveClusterSeekMap]
 *   backed by [MkvClusterIndex] so -10s / +10s skips work cleanly inside buffered bytes!
 */
@UnstableApi
class SmartExtractorsFactory(
    private val session: DownloadEndpointSession?,
    @Volatile private var subtitleParserFactory: SubtitleParser.Factory = DefaultSubtitleParserFactory()
) : ExtractorsFactory {

    private val delegate = DefaultExtractorsFactory()
        .setSubtitleParserFactory(subtitleParserFactory)
        .setConstantBitrateSeekingEnabled(true)

    @Suppress("OVERRIDE_DEPRECATION", "DEPRECATION")
    override fun experimentalSetTextTrackTranscodingEnabled(textTrackTranscodingEnabled: Boolean): ExtractorsFactory {
        delegate.experimentalSetTextTrackTranscodingEnabled(textTrackTranscodingEnabled)
        return this
    }

    override fun setSubtitleParserFactory(subtitleParserFactory: SubtitleParser.Factory): ExtractorsFactory {
        this.subtitleParserFactory = subtitleParserFactory
        delegate.setSubtitleParserFactory(subtitleParserFactory)
        return this
    }

    override fun experimentalSetCodecsToParseWithinGopSampleDependencies(codecsToParseWithinGopSampleDependencies: Int): ExtractorsFactory {
        delegate.experimentalSetCodecsToParseWithinGopSampleDependencies(codecsToParseWithinGopSampleDependencies)
        return this
    }

    override fun setParseHagcMetadata(parseHagcMetadata: Boolean): ExtractorsFactory {
        delegate.setParseHagcMetadata(parseHagcMetadata)
        return this
    }

    override fun createExtractors(): Array<Extractor> =
        wrapExtractors(delegate.createExtractors())

    override fun createExtractors(uri: Uri, responseHeaders: Map<String, List<String>>): Array<Extractor> =
        wrapExtractors(delegate.createExtractors(uri, responseHeaders))

    private fun wrapExtractors(base: Array<Extractor>): Array<Extractor> {
        val activeSession = session ?: return base
        val parserFactory = subtitleParserFactory
        return base.map { ext ->
            if (ext is MatroskaExtractor) {
                AdaptiveMatroskaExtractor(activeSession, parserFactory)
            } else {
                ext
            }
        }.toTypedArray()
    }
}

/**
 * Adaptive MKV/WebM extractor that checks [DownloadEndpointSession.supportsRange] dynamically
 * when stream extraction begins:
 * - Range supported -> standard [MatroskaExtractor] with full Cues seeking.
 * - No Range support -> [MatroskaExtractor.FLAG_DISABLE_SEEK_FOR_CUES] + live cluster indexing.
 */
@UnstableApi
private class AdaptiveMatroskaExtractor(
    private val session: DownloadEndpointSession,
    private val subtitleParserFactory: SubtitleParser.Factory
) : Extractor {

    private var inner: Extractor? = null

    private fun ensureInner(): Extractor {
        inner?.let { return it }
        val supportsRange = if (session.initialized) session.supportsRange else true
        val created: Extractor = if (supportsRange) {
            MatroskaExtractor(subtitleParserFactory)
        } else {
            LiveBufferedMatroskaExtractor(session, subtitleParserFactory)
        }
        inner = created
        return created
    }

    override fun sniff(input: ExtractorInput): Boolean {
        val probe = MatroskaExtractor(subtitleParserFactory)
        return probe.sniff(input)
    }

    override fun init(output: ExtractorOutput) {
        val innerExtractor = ensureInner()
        if (innerExtractor is LiveBufferedMatroskaExtractor) {
            val wrappedOutput = object : ExtractorOutput {
                override fun track(id: Int, type: Int): TrackOutput = output.track(id, type)

                override fun endTracks() = output.endTracks()

                override fun seekMap(seekMap: SeekMap) {
                    if (seekMap.isSeekable) {
                        output.seekMap(seekMap)
                    } else {
                        val dur = seekMap.durationUs
                        session.mkvClusterIndex.durationUs = dur
                        output.seekMap(LiveClusterSeekMap(dur, session))
                    }
                }
            }
            innerExtractor.init(wrappedOutput)
        } else {
            innerExtractor.init(output)
        }
    }

    override fun read(input: ExtractorInput, seekPosition: PositionHolder): Int =
        ensureInner().read(input, seekPosition)

    override fun seek(position: Long, timeUs: Long) {
        inner?.seek(position, timeUs)
    }

    override fun release() {
        inner?.release()
        inner = null
    }
}

@UnstableApi
private class LiveBufferedMatroskaExtractor(
    private val session: DownloadEndpointSession,
    subtitleParserFactory: SubtitleParser.Factory
) : MatroskaExtractor(subtitleParserFactory, FLAG_DISABLE_SEEK_FOR_CUES) {

    private val clusterIndex = session.mkvClusterIndex
    private var lastClusterContentPos: Long = -1L
    private var activeClusterElementStart: Long = -1L

    override fun startMasterElement(id: Int, contentPosition: Long, contentSize: Long) {
        super.startMasterElement(id, contentPosition, contentSize)
        if (id == ID_CLUSTER) {
            lastClusterContentPos = contentPosition
            activeClusterElementStart = findClusterElementStart(contentPosition)
        }
    }

    override fun integerElement(id: Int, value: Long) {
        super.integerElement(id, value)
        if (id == ID_TIMECODE_SCALE && value > 0) {
            clusterIndex.timecodeScaleNs = value
        } else if (id == ID_TIME_CODE && activeClusterElementStart >= 0) {
            val timeUs = (value * clusterIndex.timecodeScaleNs) / 1000L
            clusterIndex.recordCluster(timeUs, activeClusterElementStart)
            session.scanMkvAhead()
        }
    }

    private fun findClusterElementStart(contentPos: Long): Long {
        val lookback = minOf(12L, contentPos).toInt()
        if (lookback >= 5) {
            val buf = ByteArray(lookback)
            val start = contentPos - lookback
            val read = session.readCachedImmediate(start, buf, lookback)
            if (read >= 5) {
                for (i in 0..(read - 5)) {
                    if (buf[i] == 0x1F.toByte() &&
                        buf[i + 1] == 0x43.toByte() &&
                        buf[i + 2] == 0xB6.toByte() &&
                        buf[i + 3] == 0x75.toByte()
                    ) {
                        return start + i
                    }
                }
            }
        }
        return maxOf(0L, contentPos - 5)
    }

    companion object {
        private const val ID_CLUSTER = 0x1F43B675
        private const val ID_TIMECODE_SCALE = 0x2AD7B1
        private const val ID_TIME_CODE = 0xE7
    }
}

@UnstableApi
private class LiveClusterSeekMap(
    private val durationUs: Long,
    private val session: DownloadEndpointSession
) : SeekMap {

    override fun isSeekable(): Boolean = !session.mkvClusterIndex.isEmpty()

    override fun getDurationUs(): Long = durationUs

    override fun getSeekPoints(timeUs: Long): SeekMap.SeekPoints {
        session.scanMkvAhead()
        val entry = session.mkvClusterIndex.findClusterForTime(
            targetTimeUs = timeUs.coerceAtLeast(0L),
            validFromOffset = session.ringValidStart()
        ) ?: return SeekMap.SeekPoints(SeekPoint.START)

        val point = SeekPoint(entry.timeUs, entry.byteOffset)
        return SeekMap.SeekPoints(point)
    }
}
