package com.streamplay.app.stream

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.io.File

class CacheAndMkvIndexTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun boundedBlockCachePinsHeadAndTailAndDeletesFileOnClose() {
        val cacheFile = File(tempFolder.root, "range_test.tmp")
        val blockSize = 1024
        // 10 blocks total, max 9 slots (pins 4 head + 4 tail -> only 1 unpinned middle slot!)
        val totalLength = 10L * blockSize
        val cache = BoundedBlockCacheFile(
            file = cacheFile,
            totalLength = totalLength,
            blockSize = blockSize,
            maxCacheBytes = 9L * blockSize
        )

        fun blockBytes(id: Int) = ByteArray(blockSize) { (id + 1).toByte() }

        cache.writeBlock(0, blockBytes(0), blockSize) // pinned head
        cache.writeBlock(9, blockBytes(9), blockSize) // pinned tail
        cache.writeBlock(4, blockBytes(4), blockSize) // unpinned
        cache.writeBlock(5, blockBytes(5), blockSize) // should evict or fit

        // Head and tail stay pinned
        val out = ByteArray(blockSize)
        assertEquals(blockSize, cache.read(0L, out, 0, blockSize))
        assertArrayEquals(blockBytes(0), out)
        assertEquals(blockSize, cache.read(9L * blockSize, out, 0, blockSize))
        assertArrayEquals(blockBytes(9), out)

        assertTrue(cacheFile.exists())
        cache.close()
        assertFalse(cacheFile.exists())
    }

    @Test
    fun pinnedRingCachePreservesHeaderAndEvictsOldMiddleSlices() {
        val file = File(tempFolder.root, "ring_test.tmp")
        val cache = PinnedRingCacheFile(
            file = file,
            pinnedHeaderBytes = 100L,
            ringCapacityBytes = 200L
        )

        // Write 0..99 (header), then 100..499 (400 bytes -> ring keeps 300..499)
        val payload = ByteArray(500) { i -> (i % 127).toByte() }
        cache.append(payload, payload.size)
        cache.markEof()

        assertEquals(300L, cache.ringValidStart())
        assertEquals(300L, cache.diskBytesUsed())

        // Header 0..99 still intact!
        val headOut = ByteArray(100)
        assertEquals(100, cache.readBlocking(0L, headOut, 0, 100))
        assertArrayEquals(payload.copyOfRange(0, 100), headOut)

        // Recent ring tail 300..499 still intact!
        val tailOut = ByteArray(200)
        var readTotal = 0
        while (readTotal < 200) {
            val n = cache.readBlocking(300L + readTotal, tailOut, readTotal, 200 - readTotal)
            assertTrue(n > 0)
            readTotal += n
        }
        assertArrayEquals(payload.copyOfRange(300, 500), tailOut)

        // Evicted slice at 150 throws EvictedOffsetException
        assertThrows(EvictedOffsetException::class.java) {
            cache.readBlocking(150L, ByteArray(16), 0, 16)
        }

        cache.close()
        assertFalse(file.exists())
    }

    @Test
    fun mkvClusterIndexWalksChainedClustersAndHandlesCrc32() {
        val ring = PinnedRingCacheFile(File(tempFolder.root, "mkv_idx.tmp"))
        val out = ByteArrayOutputStream()

        // Pad 32-byte EBML prefix before Cluster 0
        out.write(ByteArray(32))

        fun buildCluster(timecodeMs: Int, withCrc32: Boolean, payloadLen: Int): ByteArray {
            val body = ByteArrayOutputStream()
            if (withCrc32) {
                // CRC-32 element: ID 0xBF, VINT size 4 (0x84), 4 dummy bytes
                body.write(byteArrayOf(0xBF.toByte(), 0x84.toByte(), 1, 2, 3, 4))
            }
            // Timecode element: ID 0xE7, VINT size 2 (0x82), 2-byte big-endian timecode
            body.write(byteArrayOf(0xE7.toByte(), 0x82.toByte(), ((timecodeMs ushr 8) and 0xFF).toByte(), (timecodeMs and 0xFF).toByte()))
            body.write(ByteArray(payloadLen) { 0x55 })
            val bodyBytes = body.toByteArray()

            // Cluster element: ID 1F 43 B6 75 + 2-byte VINT size (0x4000 | len)
            val cluster = ByteArrayOutputStream()
            cluster.write(byteArrayOf(0x1F, 0x43, 0xB6.toByte(), 0x75))
            val sz = bodyBytes.size
            cluster.write(byteArrayOf((0x40 or ((sz ushr 8) and 0x3F)).toByte(), (sz and 0xFF).toByte()))
            cluster.write(bodyBytes)
            return cluster.toByteArray()
        }

        val c0Offset = out.size().toLong()
        out.write(buildCluster(timecodeMs = 0, withCrc32 = true, payloadLen = 80))
        val c1Offset = out.size().toLong()
        out.write(buildCluster(timecodeMs = 5_000, withCrc32 = false, payloadLen = 80))
        val c2Offset = out.size().toLong()
        out.write(buildCluster(timecodeMs = 12_000, withCrc32 = true, payloadLen = 80))

        val bytes = out.toByteArray()
        ring.append(bytes, bytes.size)

        val index = MkvClusterIndex()
        // Anchor Cluster 0 as MatroskaExtractor does
        index.recordCluster(0L, c0Offset)
        index.scanAheadInCache(ring)

        assertEquals(3, index.count())
        assertEquals(12_000_000L, index.maxBufferedTimeUs())

        val seek10s = index.findClusterForTime(10_000_000L)
        assertNotNull(seek10s)
        assertEquals(5_000_000L, seek10s!!.timeUs)
        assertEquals(c1Offset, seek10s.byteOffset)

        val seek15s = index.findClusterForTime(15_000_000L)
        assertEquals(c2Offset, seek15s!!.byteOffset)

        ring.close()
    }
}
