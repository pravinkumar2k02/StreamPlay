package com.streamplay.app.stream

import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write

/**
 * Thread-safe incremental index of Matroska (MKV/WebM) Cluster offsets & timestamps
 * built while a non-Range (HTTP 200 OK) stream downloads into [PinnedRingCacheFile].
 * Enables instant -10s/+10s and timeline seeking inside buffered content even when
 * the server refuses Range requests and MKV Cues at EOF are not yet downloaded.
 */
class MkvClusterIndex {

    data class Entry(val timeUs: Long, val byteOffset: Long)

    private val lock = ReentrantReadWriteLock()
    private val entries = ArrayList<Entry>()
    private var scanCursorOffset: Long = -1L
    private var firstClusterOffset: Long = -1L

    @Volatile
    var timecodeScaleNs: Long = 1_000_000L

    @Volatile
    var durationUs: Long = -1L

    fun recordCluster(timeUs: Long, byteOffset: Long) {
        if (timeUs < 0 || byteOffset < 0) return
        lock.write {
            if (firstClusterOffset < 0) {
                firstClusterOffset = byteOffset
            }
            val last = entries.lastOrNull()
            if (last == null || byteOffset > last.byteOffset) {
                if (last == null || timeUs >= last.timeUs) {
                    entries.add(Entry(timeUs, byteOffset))
                }
            }
            if (byteOffset > scanCursorOffset) {
                scanCursorOffset = byteOffset
            }
        }
    }

    fun isEmpty(): Boolean = lock.read { entries.isEmpty() }

    fun maxBufferedTimeUs(): Long = lock.read { entries.lastOrNull()?.timeUs ?: 0L }

    fun minBufferedTimeUs(validFromOffset: Long): Long = lock.read {
        entries.firstOrNull { it.byteOffset >= validFromOffset }?.timeUs ?: 0L
    }

    fun count(): Int = lock.read { entries.size }

    fun findClusterForTime(targetTimeUs: Long, validFromOffset: Long = 0L): Entry? = lock.read {
        if (entries.isEmpty()) return null
        val startIndex = entries.indexOfFirst { it.byteOffset >= validFromOffset }
        if (startIndex < 0) return null

        var lo = startIndex
        var hi = entries.size - 1
        var best = entries[startIndex]
        while (lo <= hi) {
            val mid = (lo + hi) ushr 1
            val candidate = entries[mid]
            if (candidate.timeUs <= targetTimeUs) {
                best = candidate
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }
        best
    }

    /**
     * Walks forward Cluster-by-Cluster inside [cache] starting from the last known Cluster
     * using exact EBML element sizes (`1F 43 B6 75` + VINT size + `E7` Timecode).
     * Never scans video payload blindly, avoiding false positives.
     */
    fun scanAheadInCache(cache: PinnedRingCacheFile) {
        val startFrom = lock.read {
            if (scanCursorOffset >= 0) scanCursorOffset else firstClusterOffset
        }
        if (startFrom < 0) return

        val headerBuf = ByteArray(64)
        var pos = maxOf(startFrom, cache.ringValidStart())
        val limit = cache.bytesWritten

        while (pos + 16 <= limit) {
            val read = cache.readImmediate(pos, headerBuf, 0, minOf(64, (limit - pos).toInt()))
            if (read < 8) break

            // Verify Cluster ID 0x1F 0x43 0xB6 0x75
            if (headerBuf[0] != 0x1F.toByte() ||
                headerBuf[1] != 0x43.toByte() ||
                headerBuf[2] != 0xB6.toByte() ||
                headerBuf[3] != 0x75.toByte()
            ) {
                break
            }

            val sizeVint = readEbmlVint(headerBuf, 4, read) ?: break
            val contentStart = pos + 4 + sizeVint.bytesConsumed
            val clusterSize = sizeVint.value

            // Parse Timecode child (0xE7), skipping optional leading CRC-32 (0xBF) or Void (0xEC)
            var childStart = 4 + sizeVint.bytesConsumed
            for (skipAttempt in 0 until 3) {
                if (childStart + 2 > read) break
                val childId = headerBuf[childStart].toInt() and 0xFF
                if (childId == 0xBF || childId == 0xEC) {
                    val skipLenVint = readEbmlVint(headerBuf, childStart + 1, read) ?: break
                    if (skipLenVint.isUnknownSize) break
                    childStart += 1 + skipLenVint.bytesConsumed + skipLenVint.value.toInt()
                } else {
                    break
                }
            }
            if (childStart + 2 <= read && headerBuf[childStart] == 0xE7.toByte()) {
                val tcLenVint = readEbmlVint(headerBuf, childStart + 1, read)
                if (tcLenVint != null && tcLenVint.value in 1..8) {
                    val tcBytes = tcLenVint.value.toInt()
                    val tcDataStart = childStart + 1 + tcLenVint.bytesConsumed
                    if (tcDataStart + tcBytes <= read) {
                        var tcVal = 0L
                        for (i in 0 until tcBytes) {
                            tcVal = (tcVal shl 8) or (headerBuf[tcDataStart + i].toLong() and 0xFFL)
                        }
                        val timeUs = (tcVal * timecodeScaleNs) / 1000L
                        recordCluster(timeUs, pos)
                    }
                }
            }

            if (sizeVint.isUnknownSize || clusterSize <= 0L) break
            val nextPos = contentStart + clusterSize
            if (nextPos <= pos) break
            pos = nextPos
        }
    }

    data class EbmlVint(val value: Long, val bytesConsumed: Int, val isUnknownSize: Boolean)

    companion object {
        fun readEbmlVint(buf: ByteArray, offset: Int, limit: Int): EbmlVint? {
            if (offset >= limit) return null
            val first = buf[offset].toInt() and 0xFF
            if (first == 0) return null
            val length = Integer.numberOfLeadingZeros(first) - 24 + 1
            if (length !in 1..8 || offset + length > limit) return null

            val mask = (1 shl (8 - length)) - 1
            var value = (first and mask).toLong()
            for (i in 1 until length) {
                value = (value shl 8) or (buf[offset + i].toLong() and 0xFFL)
            }
            val unknownValue = (1L shl (7 * length)) - 1L
            return EbmlVint(value, length, value == unknownValue)
        }
    }
}
