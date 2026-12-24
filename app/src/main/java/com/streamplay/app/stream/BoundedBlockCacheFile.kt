package com.streamplay.app.stream

import java.io.Closeable
import java.io.File
import java.io.RandomAccessFile
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * Ephemeral block-level disk cache in app cacheDir for Range-capable (HTTP 206) streams.
 * Keeps disk usage strictly bounded via LRU eviction of middle blocks while pinning
 * container header (first ~1 MB) and tail (last ~1 MB, where MP4 moov / MKV Cues live).
 */
class BoundedBlockCacheFile(
    private val file: File,
    private val totalLength: Long,
    val blockSize: Int = DEFAULT_BLOCK_SIZE,
    maxCacheBytes: Long = DEFAULT_MAX_CACHE_BYTES
) : Closeable {

    private data class SlotEntry(
        val slotIndex: Int,
        var validBytes: Int
    )

    private val lock = ReentrantLock()
    private val raf: RandomAccessFile
    private val maxSlots: Int = (maxCacheBytes / blockSize).toInt().coerceAtLeast(16)
    private val totalBlocks: Long = if (totalLength > 0) (totalLength + blockSize - 1) / blockSize else -1L

    private val slotsByBlock = HashMap<Long, SlotEntry>()
    private val lruUnpinned = LinkedHashSet<Long>()
    private var nextFreeSlot = 0
    @Volatile
    private var closed = false

    init {
        file.parentFile?.mkdirs()
        if (file.exists()) file.delete()
        raf = RandomAccessFile(file, "rw")
    }

    private fun isPinned(blockIndex: Long): Boolean {
        if (blockIndex < PINNED_HEAD_BLOCKS) return true
        if (totalBlocks > 0 && blockIndex >= totalBlocks - PINNED_TAIL_BLOCKS) return true
        return false
    }

    fun read(offset: Long, dest: ByteArray, destOffset: Int, length: Int): Int {
        if (closed || offset < 0 || length <= 0) return 0
        val blockIndex = offset / blockSize
        val inBlockOffset = (offset % blockSize).toInt()

        return lock.withLock {
            if (closed) return 0
            val entry = slotsByBlock[blockIndex] ?: return 0
            if (inBlockOffset >= entry.validBytes) return 0

            val toRead = minOf(length, entry.validBytes - inBlockOffset)
            raf.seek(entry.slotIndex.toLong() * blockSize + inBlockOffset)
            val read = raf.read(dest, destOffset, toRead)
            if (read > 0 && !isPinned(blockIndex)) {
                lruUnpinned.remove(blockIndex)
                lruUnpinned.add(blockIndex)
            }
            read.coerceAtLeast(0)
        }
    }

    fun hasByte(offset: Long): Boolean {
        if (closed || offset < 0) return false
        val blockIndex = offset / blockSize
        val inBlockOffset = (offset % blockSize).toInt()
        return lock.withLock {
            val entry = slotsByBlock[blockIndex] ?: return false
            inBlockOffset < entry.validBytes
        }
    }

    fun writeBlock(blockIndex: Long, data: ByteArray, length: Int) {
        if (closed || length <= 0 || length > blockSize) return
        lock.withLock {
            if (closed) return
            val existing = slotsByBlock[blockIndex]
            val slotIndex = if (existing != null) {
                if (existing.validBytes >= length) {
                    if (!isPinned(blockIndex)) {
                        lruUnpinned.remove(blockIndex)
                        lruUnpinned.add(blockIndex)
                    }
                    return
                }
                existing.slotIndex
            } else {
                allocateSlotLocked(blockIndex)
            }

            raf.seek(slotIndex.toLong() * blockSize)
            raf.write(data, 0, length)
            slotsByBlock[blockIndex] = SlotEntry(slotIndex, length)
            if (!isPinned(blockIndex)) {
                lruUnpinned.remove(blockIndex)
                lruUnpinned.add(blockIndex)
            }
        }
    }

    fun cachedBytesCount(): Long = lock.withLock {
        slotsByBlock.values.sumOf { it.validBytes.toLong() }
    }

    private fun allocateSlotLocked(forBlock: Long): Int {
        if (nextFreeSlot < maxSlots) {
            return nextFreeSlot++
        }
        val evictBlock = lruUnpinned.firstOrNull()
        if (evictBlock != null) {
            lruUnpinned.remove(evictBlock)
            val evicted = slotsByBlock.remove(evictBlock)
            if (evicted != null) return evicted.slotIndex
        }
        // Fallback if somehow all slots were pinned (only possible with tiny maxSlots)
        val anyOther = slotsByBlock.keys.firstOrNull { it != forBlock }
        if (anyOther != null) {
            val evicted = slotsByBlock.remove(anyOther)
            if (evicted != null) return evicted.slotIndex
        }
        return 0
    }

    override fun close() {
        lock.withLock {
            if (closed) return
            closed = true
            runCatching { raf.close() }
            runCatching { file.delete() }
        }
    }

    companion object {
        const val DEFAULT_BLOCK_SIZE = 256 * 1024 // 256 KB
        const val DEFAULT_MAX_CACHE_BYTES = 128L * 1024 * 1024 // 128 MB max ephemeral cache
        private const val PINNED_HEAD_BLOCKS = 4L // First 1 MB
        private const val PINNED_TAIL_BLOCKS = 4L // Last 1 MB
    }
}
