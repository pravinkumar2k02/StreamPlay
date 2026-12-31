package com.streamplay.app.stream

import java.io.Closeable
import java.io.EOFException
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

class EvictedOffsetException(val requestedOffset: Long, val validFromOffset: Long) :
    IOException("Offset $requestedOffset scrolled out of rolling stream buffer (available from $validFromOffset)")

/**
 * Ephemeral sequential ring cache for non-Range (HTTP 200 OK) download endpoints.
 * Pins the first [pinnedHeaderBytes] (2 MB) permanently so container headers stay readable,
 * and stores subsequent bytes in a bounded circular window of [ringCapacityBytes] on disk
 * so backward skips (-10s / -30s) work instantaneously without filling device storage.
 */
class PinnedRingCacheFile(
    private val file: File,
    val pinnedHeaderBytes: Long = DEFAULT_PINNED_HEADER_BYTES,
    val ringCapacityBytes: Long = DEFAULT_RING_CAPACITY_BYTES
) : Closeable {

    private val lock = ReentrantLock()
    private val dataAvailable = lock.newCondition()
    private val raf: RandomAccessFile

    @Volatile
    var bytesWritten: Long = 0L
        private set

    @Volatile
    var isEof: Boolean = false
        private set

    @Volatile
    var streamError: String? = null
        private set

    @Volatile
    private var closed = false

    /** Goes up every time the buffer is rewound; writes from an earlier download are then ignored. */
    @Volatile
    var generation: Int = 0
        private set

    @Volatile
    private var waitingReaders = 0

    /** Changes whenever the download gets further, which restarts the timeout of waiting readers. */
    private var progress = 0L

    val hasWaitingReader: Boolean get() = waitingReaders > 0

    init {
        require(pinnedHeaderBytes > 0)
        require(ringCapacityBytes > 0)
        file.parentFile?.mkdirs()
        if (file.exists()) file.delete()
        raf = RandomAccessFile(file, "rw")
    }

    fun ringValidStart(): Long {
        val written = bytesWritten
        return if (written <= pinnedHeaderBytes + ringCapacityBytes) {
            0L
        } else {
            written - ringCapacityBytes
        }
    }

    fun diskBytesUsed(): Long {
        val written = bytesWritten
        return minOf(written, pinnedHeaderBytes + ringCapacityBytes)
    }

    /** Whether [offset] was buffered once and has since been overwritten. */
    fun isEvicted(offset: Long): Boolean =
        offset >= pinnedHeaderBytes && offset < bytesWritten - ringCapacityBytes

    /** Forgets everything after the pinned header, ready for the file to be downloaded again. */
    fun rewind() {
        lock.withLock {
            generation++
            bytesWritten = minOf(bytesWritten, pinnedHeaderBytes)
            isEof = false
            streamError = null
            dataAvailable.signalAll()
        }
    }

    /** Keeps readers waiting while a download is catching up and has nothing new to store yet. */
    fun noteProgress() {
        lock.withLock { progress++ }
    }

    /** Returns false if nothing more should be written by this download. */
    fun append(buffer: ByteArray, length: Int, generation: Int = this.generation): Boolean {
        lock.withLock {
            if (closed || generation != this.generation) return false
            if (length <= 0) return true
            progress++
            var srcOff = 0
            var remaining = length
            while (remaining > 0) {
                val pos = bytesWritten
                if (pos < pinnedHeaderBytes) {
                    val toHeader = minOf(remaining.toLong(), pinnedHeaderBytes - pos).toInt()
                    raf.seek(pos)
                    raf.write(buffer, srcOff, toHeader)
                    bytesWritten += toHeader
                    srcOff += toHeader
                    remaining -= toHeader
                } else {
                    val rel = (pos - pinnedHeaderBytes) % ringCapacityBytes
                    val contiguousSpace = (ringCapacityBytes - rel).toInt()
                    val toRing = minOf(remaining, contiguousSpace)
                    raf.seek(pinnedHeaderBytes + rel)
                    raf.write(buffer, srcOff, toRing)
                    bytesWritten += toRing
                    srcOff += toRing
                    remaining -= toRing
                }
            }
            dataAvailable.signalAll()
            return true
        }
    }

    fun markEof(generation: Int = this.generation) {
        lock.withLock {
            if (generation != this.generation) return
            isEof = true
            dataAvailable.signalAll()
        }
    }

    fun markError(message: String, generation: Int = this.generation) {
        lock.withLock {
            if (generation != this.generation) return
            if (streamError == null) streamError = message
            dataAvailable.signalAll()
        }
    }

    /**
     * Reads cached bytes synchronously without blocking. Returns 0 if offset is not yet buffered,
     * or -1 if offset has been evicted from the ring.
     */
    fun readImmediate(offset: Long, dest: ByteArray, destOffset: Int, length: Int): Int {
        if (offset < 0 || length <= 0) return 0
        return lock.withLock {
            if (closed) return -1
            if (offset >= bytesWritten) return 0
            readAvailableLocked(offset, dest, destOffset, length)
        }
    }

    /**
     * Blocks until at least 1 byte is available at [offset], EOF is reached, stream errors,
     * or the calling thread is interrupted / session is closed. [waitTimeoutMs] is how long
     * the download may stand still, not how long the whole wait may take.
     */
    @Throws(IOException::class)
    fun readBlocking(offset: Long, dest: ByteArray, destOffset: Int, length: Int, waitTimeoutMs: Long = 30_000L): Int {
        if (length == 0) return 0
        if (offset < 0) throw EOFException("Negative offset: $offset")

        lock.withLock {
            val timeoutNs = TimeUnit.MILLISECONDS.toNanos(waitTimeoutMs)
            var deadlineNs = System.nanoTime() + timeoutNs
            var seenProgress = progress
            while (true) {
                if (closed) return -1
                if (Thread.currentThread().isInterrupted) {
                    throw IOException("Stream read interrupted")
                }

                val written = bytesWritten
                if (offset < written) {
                    val read = readAvailableLocked(offset, dest, destOffset, length)
                    if (read == -2) {
                        val validFrom = maxOf(pinnedHeaderBytes, written - ringCapacityBytes)
                        throw EvictedOffsetException(offset, validFrom)
                    }
                    return read
                }

                // Nothing yet at offset
                streamError?.let { throw IOException(it) }
                if (isEof) return -1

                if (progress != seenProgress) {
                    seenProgress = progress
                    deadlineNs = System.nanoTime() + timeoutNs
                }
                val remainingNs = deadlineNs - System.nanoTime()
                if (remainingNs <= 0L) {
                    throw IOException("Timed out waiting for stream buffer at byte $offset")
                }
                waitingReaders++
                try {
                    dataAvailable.await(minOf(remainingNs, TimeUnit.MILLISECONDS.toNanos(500)), TimeUnit.NANOSECONDS)
                } catch (_: InterruptedException) {
                    Thread.currentThread().interrupt()
                    throw IOException("Stream wait interrupted")
                } finally {
                    waitingReaders--
                }
            }
        }
    }

    private fun readAvailableLocked(offset: Long, dest: ByteArray, destOffset: Int, length: Int): Int {
        val written = bytesWritten
        if (offset >= written) return 0

        if (offset < pinnedHeaderBytes) {
            val available = minOf(written, pinnedHeaderBytes) - offset
            val toRead = minOf(length.toLong(), available).toInt()
            raf.seek(offset)
            return raf.read(dest, destOffset, toRead)
        }

        val ringMinValid = maxOf(pinnedHeaderBytes, written - ringCapacityBytes)
        if (offset < ringMinValid) {
            return -2 // Evicted from rolling ring
        }

        val rel = (offset - pinnedHeaderBytes) % ringCapacityBytes
        val contiguousRing = ringCapacityBytes - rel
        val availableFromWritten = written - offset
        val toRead = minOf(length.toLong(), contiguousRing, availableFromWritten).toInt()
        raf.seek(pinnedHeaderBytes + rel)
        return raf.read(dest, destOffset, toRead)
    }

    override fun close() {
        lock.withLock {
            if (closed) return
            closed = true
            dataAvailable.signalAll()
            runCatching { raf.close() }
            runCatching { file.delete() }
        }
    }

    companion object {
        const val DEFAULT_PINNED_HEADER_BYTES = 2L * 1024 * 1024 // 2 MB
        const val DEFAULT_RING_CAPACITY_BYTES = 256L * 1024 * 1024 // 256 MB rolling cache
    }
}
