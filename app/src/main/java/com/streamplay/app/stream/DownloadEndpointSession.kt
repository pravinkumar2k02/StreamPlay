package com.streamplay.app.stream

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import okhttp3.Call
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.util.UUID
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

class StreamOpenException(
    message: String,
    val statusCode: Int? = null,
    val isHtmlResponse: Boolean = false
) : IOException(message)

data class StreamStats(
    val displayTitle: String = "",
    val containerFormat: ContainerFormat = ContainerFormat.UNKNOWN,
    val supportsRange: Boolean = false,
    val totalBytes: Long = -1L,
    val bufferedBytes: Long = 0L,
    val streamCursorBytes: Long = 0L,
    val speedBytesPerSec: Long = 0L,
    val isBufferingComplete: Boolean = false,
    val resolvedUrl: String = "",
    val errorMessage: String? = null
)

/**
 * Turns ANY HTTP/HTTPS download endpoint (even those returning Content-Disposition: attachment,
 * application/octet-stream, rejecting HEAD, redirecting, requiring cookies/headers, or ignoring
 * Range requests with HTTP 200 OK) into a streamable, ephemeral-cached byte source.
 *
 * Temporary cache files live strictly inside [cacheDir] and are deleted on [close].
 */
class DownloadEndpointSession(
    val request: StreamRequest,
    private val cacheDir: File,
    private val client: OkHttpClient = HttpClientFactory.create(request.allowInsecureTls),
    private val maxRangeCacheBytes: Long = BoundedBlockCacheFile.DEFAULT_MAX_CACHE_BYTES,
    private val ringCapacityBytes: Long = PinnedRingCacheFile.DEFAULT_RING_CAPACITY_BYTES
) : Closeable {

    private val sessionId = UUID.randomUUID().toString().take(8)
    private val probeLock = ReentrantLock()
    private val rangeIoLock = ReentrantLock()

    private val _stats = MutableStateFlow(StreamStats(displayTitle = request.title ?: "Connecting..."))
    val stats: StateFlow<StreamStats> = _stats.asStateFlow()

    val mkvClusterIndex = MkvClusterIndex()

    @Volatile
    var initialized: Boolean = false
        private set

    @Volatile
    var supportsRange: Boolean = false
        private set

    @Volatile
    var totalLength: Long = -1L
        private set

    @Volatile
    var containerFormat: ContainerFormat = ContainerFormat.UNKNOWN
        private set

    @Volatile
    var resolvedUrl: String = request.url
        private set

    @Volatile
    var displayTitle: String = request.title ?: "Stream Video"
        private set

    @Volatile
    private var closed = false

    // Range mode state
    private var blockCache: BoundedBlockCacheFile? = null
    private var activeRangeCall: Call? = null
    private var activeRangeResponse: Response? = null
    private var activeRangeStream: InputStream? = null
    private var activeRangePos: Long = -1L
    private val blockAssembler = ByteArray(BoundedBlockCacheFile.DEFAULT_BLOCK_SIZE)
    private var stagingBlockIndex: Long = -1L
    private var stagingBlockFilled: Int = 0

    // Sequential (HTTP 200 non-Range) mode state
    private var ringCache: PinnedRingCacheFile? = null
    private val pumpLock = Any()

    @Volatile
    private var sequentialCall: Call? = null
    private var sequentialThread: Thread? = null

    /** Where the player is reading; the download may not run far enough ahead to overwrite it. */
    @Volatile
    private var readerPosition = 0L

    @Volatile
    private var probeCall: Call? = null

    // Speed measurement
    private var speedWindowStartMs = System.currentTimeMillis()
    private var speedWindowBytes = 0L

    @Throws(IOException::class)
    fun ensureInitialized() {
        if (initialized) return
        probeLock.withLock {
            if (initialized) return
            if (closed) throw IOException("Stream session is closed")
            probeAndStart()
            initialized = true
        }
    }

    private fun probeAndStart() {
        val originHost = request.originHost()
        var response = executeProbe(request.url, originHost, useRangeProbe = true)

        // Some download endpoints fail with 400/416/501 when a Range header is sent at all
        if (response.code == 416 || response.code == 400 || response.code == 501) {
            response.close()
            response = executeProbe(request.url, originHost, useRangeProbe = false)
        }

        val status = response.code
        if (status !in 200..299) {
            response.close()
            val hint = when (status) {
                401, 403 -> "HTTP $status (Access denied — check Cookie / Authorization / Referer headers or use Web Catcher)"
                404 -> "HTTP 404 (Download link not found or expired)"
                else -> "Server returned HTTP $status"
            }
            updateError(hint)
            throw StreamOpenException(hint, statusCode = status)
        }

        resolvedUrl = response.request.url.toString()
        val contentType = response.header("Content-Type")
        val contentDisposition = response.header("Content-Disposition")
        val detectedName = ContainerSniffer.parseContentDispositionFilename(contentDisposition)
            ?: ContainerSniffer.extractUrlFileName(resolvedUrl)
            ?: ContainerSniffer.extractUrlFileName(request.url)

        displayTitle = request.title?.takeIf { it.isNotBlank() }
            ?: detectedName
            ?: "Stream Video"

        val contentRange = response.header("Content-Range")
        val parsedRangeTotal = parseTotalFromContentRange(contentRange)
        val isPartial = status == 206 && contentRange != null

        val body = response.body
        val stream = body.byteStream()
        val probeBytes = readAtMost(stream, PROBE_BYTES)

        val format = ContainerSniffer.sniff(
            headerBytes = probeBytes,
            length = probeBytes.size,
            contentType = contentType,
            fileName = detectedName,
            url = resolvedUrl
        )
        containerFormat = format

        if (format == ContainerFormat.HTML) {
            response.close()
            val msg = "Download endpoint returned an HTML page instead of video (login/captcha required — try opening the link in Web Catcher)."
            updateError(msg)
            throw StreamOpenException(msg, statusCode = status, isHtmlResponse = true)
        }

        if (format.isAdaptiveManifest) {
            response.close()
            supportsRange = true
            totalLength = -1L
            publishStats()
            return
        }

        if (isPartial) {
            supportsRange = true
            totalLength = parsedRangeTotal ?: -1L
            val cacheFile = File(cacheDir, "stream_range_$sessionId.tmp")
            val cache = BoundedBlockCacheFile(cacheFile, totalLength, maxCacheBytes = maxRangeCacheBytes)
            blockCache = cache

            // Store initial probe bytes into block 0 if we got a full block or whole tiny file
            if (probeBytes.isNotEmpty() && (probeBytes.size == cache.blockSize || probeBytes.size.toLong() == totalLength)) {
                cache.writeBlock(0L, probeBytes, probeBytes.size)
            }

            // If server ignored the end of our Range: 0-65535 and started sending more, keep stream open;
            // otherwise close probe cleanly so next read starts from a clean aligned request.
            val rangeEnd = parseEndFromContentRange(contentRange)
            if (rangeEnd != null && rangeEnd >= (totalLength - 1) && probeBytes.size < totalLength) {
                activeRangeResponse = response
                activeRangeStream = stream
                activeRangePos = probeBytes.size.toLong()
                seedStagingFromProbe(probeBytes)
            } else {
                response.close()
            }
            publishStats(bufferedDelta = probeBytes.size.toLong())
        } else {
            // HTTP 200 OK: upstream does not support Range (classic download endpoint)
            supportsRange = false
            totalLength = response.header("Content-Length")?.toLongOrNull()?.takeIf { it > 0L } ?: -1L

            val dynamicRingCap = computeSafeRingCapacity(cacheDir, ringCapacityBytes)
            val cacheFile = File(cacheDir, "stream_seq_$sessionId.tmp")
            val ring = PinnedRingCacheFile(cacheFile, ringCapacityBytes = dynamicRingCap)
            ringCache = ring
            if (probeBytes.isNotEmpty()) {
                ring.append(probeBytes, probeBytes.size)
                recordSpeed(probeBytes.size.toLong())
            }
            if (probeBytes.size.toLong() == totalLength && totalLength > 0L) {
                ring.markEof()
                response.close()
            } else {
                sequentialCall = probeCall
                startSequentialPump(response, stream, ring)
            }
            publishStats()
        }
    }

    private fun seedStagingFromProbe(probeBytes: ByteArray) {
        val blockSize = BoundedBlockCacheFile.DEFAULT_BLOCK_SIZE
        if (probeBytes.size < blockSize) {
            System.arraycopy(probeBytes, 0, blockAssembler, 0, probeBytes.size)
            stagingBlockIndex = 0L
            stagingBlockFilled = probeBytes.size
        }
    }

    private fun startSequentialPump(response: Response?, stream: InputStream?, ring: PinnedRingCacheFile) {
        val generation = ring.generation
        val t = Thread(
            { runSequentialPump(response, stream, ring, generation) },
            "StreamPump-$sessionId"
        ).apply { isDaemon = true }
        sequentialThread = t
        t.start()
    }

    /**
     * Copies a file from a server without Range support into [ring]. Waits for the player, so bytes
     * it has not reached are never overwritten, and asks for the file again if the connection drops
     * or the player has gone back further than the buffer holds.
     */
    private fun runSequentialPump(
        firstResponse: Response?,
        firstStream: InputStream?,
        ring: PinnedRingCacheFile,
        generation: Int
    ) {
        var response = firstResponse
        var stream = firstStream
        var reconnects = 0
        val buf = ByteArray(64 * 1024)

        fun replaced() = closed || ring.generation != generation

        try {
            while (!replaced()) {
                try {
                    val input = stream ?: run {
                        val reopened = reopenSequential(ring, generation) ?: return
                        response = reopened
                        reopened.body.byteStream().also {
                            stream = it
                            skipFully(it, ring.bytesWritten, buf, ring, generation)
                        }
                    }
                    if (mustWaitForReader(ring)) {
                        recordIdle()
                        Thread.sleep(PUMP_IDLE_MS)
                        continue
                    }
                    val read = input.read(buf)
                    if (read == -1) {
                        if (totalLength > 0 && ring.bytesWritten < totalLength) {
                            throw IOException("Connection closed early")
                        }
                        ring.markEof(generation)
                        break
                    }
                    if (read > 0) {
                        if (!ring.append(buf, read, generation)) break
                        reconnects = 0
                        if (containerFormat == ContainerFormat.MKV || containerFormat == ContainerFormat.WEBM) {
                            mkvClusterIndex.scanAheadInCache(ring)
                        }
                        recordSpeed(read.toLong())
                        publishStats()
                    }
                } catch (e: IOException) {
                    if (replaced()) break
                    // Without a known length there is no telling a resumed file from a different one.
                    if (totalLength <= 0 || reconnects >= MAX_PUMP_RECONNECTS) throw e
                    reconnects++
                    runCatching { response?.close() }
                    response = null
                    stream = null
                    Thread.sleep(250L * reconnects)
                }
            }
        } catch (e: IOException) {
            if (!replaced()) {
                ring.markError("Stream connection dropped: ${e.message ?: "Network error"}", generation)
                updateError(e.message)
            }
        } catch (_: Throwable) {
            if (!replaced()) ring.markError("Stream reader stopped unexpectedly", generation)
        } finally {
            runCatching { response?.close() }
            publishStats()
        }
    }

    /** Asks for the whole file again. Null if this download has been replaced meanwhile. */
    private fun reopenSequential(ring: PinnedRingCacheFile, generation: Int): Response? {
        var failure: IOException? = null
        // The redirect target may have expired, in which case the original link issues a new one.
        for (url in listOf(resolvedUrl, request.url).distinct()) {
            val call = client.newCall(buildOriginRequest(url, request.originHost()).build())
            synchronized(pumpLock) {
                if (closed || ring.generation != generation) return null
                sequentialCall = call
            }
            val response = try {
                call.execute()
            } catch (e: IOException) {
                failure = e
                continue
            }
            val length = response.header("Content-Length")?.toLongOrNull()
            val isPage = response.header("Content-Type").orEmpty().startsWith("text/html", ignoreCase = true)
            val sameFile = totalLength <= 0 || length == null || length == totalLength
            if (response.code == 200 && !isPage && sameFile) return response
            failure = IOException("The server would not send the file again (HTTP ${response.code})")
            response.close()
        }
        throw failure ?: IOException("The server would not send the file again")
    }

    private fun skipFully(
        stream: InputStream,
        count: Long,
        buf: ByteArray,
        ring: PinnedRingCacheFile,
        generation: Int
    ) {
        var remaining = count
        while (remaining > 0 && !closed && ring.generation == generation) {
            val n = stream.read(buf, 0, minOf(buf.size.toLong(), remaining).toInt())
            if (n < 0) throw IOException("Connection closed while catching up")
            remaining -= n
            ring.noteProgress()
            recordSpeed(n.toLong())
        }
    }

    /** Whether reading more now would overwrite bytes the player has not reached yet. */
    private fun mustWaitForReader(ring: PinnedRingCacheFile): Boolean {
        val fits = totalLength in 1..(ring.pinnedHeaderBytes + ring.ringCapacityBytes)
        if (fits || ring.hasWaitingReader) return false
        // A quarter of the buffer stays behind the player for skipping back.
        val ahead = ring.bytesWritten - maxOf(readerPosition, ring.pinnedHeaderBytes)
        return ahead > ring.ringCapacityBytes - ring.ringCapacityBytes / 4
    }

    /** Starts the download over because [position] has been overwritten in the buffer. */
    private fun restartSequential(ring: PinnedRingCacheFile, position: Long) {
        synchronized(pumpLock) {
            if (closed || !ring.isEvicted(position)) return
            ring.rewind()
            sequentialCall?.cancel()
            startSequentialPump(null, null, ring)
        }
    }

    private fun readSequentialAt(position: Long, dest: ByteArray, destOffset: Int, length: Int): Int {
        val ring = ringCache ?: return -1
        readerPosition = position
        var attempts = 0
        while (true) {
            restartSequential(ring, position)
            try {
                val read = ring.readBlocking(position, dest, destOffset, length)
                if (read > 0) readerPosition = position + read
                publishStats()
                return read
            } catch (e: EvictedOffsetException) {
                // The download was already writing over this spot when the player moved here.
                if (++attempts >= 3) throw e
            }
        }
    }

    @Throws(IOException::class)
    fun readAt(position: Long, dest: ByteArray, destOffset: Int, length: Int): Int {
        ensureInitialized()
        if (closed) return -1
        if (length == 0) return 0
        if (totalLength > 0 && position >= totalLength) return -1

        return if (supportsRange) {
            readRangeAt(position, dest, destOffset, length)
        } else {
            readSequentialAt(position, dest, destOffset, length)
        }
    }

    /**
     * Reads cached bytes synchronously for cluster header discovery without blocking.
     */
    fun readCachedImmediate(position: Long, dest: ByteArray, length: Int): Int {
        if (closed || !initialized) return 0
        return if (supportsRange) {
            blockCache?.read(position, dest, 0, length) ?: 0
        } else {
            ringCache?.readImmediate(position, dest, 0, length) ?: 0
        }
    }

    fun ringValidStart(): Long = ringCache?.ringValidStart() ?: 0L

    fun scanMkvAhead() {
        val ring = ringCache ?: return
        mkvClusterIndex.scanAheadInCache(ring)
    }

    private fun readRangeAt(position: Long, dest: ByteArray, destOffset: Int, length: Int): Int {
        val cache = blockCache ?: return -1
        val maxRead = if (totalLength > 0) minOf(length.toLong(), totalLength - position).toInt() else length
        if (maxRead <= 0) return -1

        // 1. Serve immediately from disk cache if present
        val cached = cache.read(position, dest, destOffset, maxRead)
        if (cached > 0) return cached

        // 2. Fetch from upstream with single serialized Range connection + automatic retry
        return rangeIoLock.withLock {
            if (closed) return -1
            // Re-check cache after acquiring lock
            val rechecked = cache.read(position, dest, destOffset, maxRead)
            if (rechecked > 0) return rechecked

            var attempts = 0
            var lastError: IOException? = null
            while (attempts < MAX_RANGE_RETRIES && !closed) {
                try {
                    ensureRangeStreamAt(position)
                    val stream = activeRangeStream ?: throw IOException("No active stream")
                    val read = stream.read(dest, destOffset, maxRead)
                    if (read == -1) {
                        closeActiveRangeStreamLocked()
                        if (totalLength > 0 && activeRangePos < totalLength) {
                            attempts++
                            Thread.sleep(250L * attempts)
                            continue
                        }
                        return -1
                    }
                    if (read > 0) {
                        feedBlockAssemblerLocked(position, dest, destOffset, read, cache)
                        activeRangePos += read
                        recordSpeed(read.toLong())
                        publishStats()
                    }
                    return read
                } catch (e: IOException) {
                    lastError = e
                    closeActiveRangeStreamLocked()
                    if (closed || Thread.currentThread().isInterrupted) break
                    attempts++
                    runCatching { Thread.sleep(250L * attempts) }
                }
            }
            val msg = lastError?.message ?: "Failed reading range at $position"
            updateError(msg)
            throw IOException(msg, lastError)
        }
    }

    private fun ensureRangeStreamAt(targetPos: Long) {
        val current = activeRangeStream
        if (current != null && activeRangePos == targetPos) return

        // If targetPos is shortly ahead (<= 256 KB), drain existing connection instead of reconnecting
        if (current != null && targetPos > activeRangePos && targetPos - activeRangePos <= SMALL_SKIP_DRAIN_BYTES) {
            val cache = blockCache
            val skipBuf = ByteArray(16 * 1024)
            while (activeRangePos < targetPos && !closed) {
                val want = minOf(skipBuf.size.toLong(), targetPos - activeRangePos).toInt()
                val n = current.read(skipBuf, 0, want)
                if (n <= 0) break
                if (cache != null) feedBlockAssemblerLocked(activeRangePos, skipBuf, 0, n, cache)
                activeRangePos += n
                recordSpeed(n.toLong())
            }
            if (activeRangePos == targetPos) return
        }

        closeActiveRangeStreamLocked()

        // Align HTTP Range start to 256 KB block boundary if targetPos is inside a fresh block
        // only when targetPos - blockStart <= 64 KB, otherwise open exact targetPos for minimal latency.
        val blockSize = cacheBlockSize()
        val blockStart = (targetPos / blockSize) * blockSize
        val fetchStart = if (targetPos - blockStart <= 64 * 1024) blockStart else targetPos

        val req = buildOriginRequest(resolvedUrl, request.originHost())
            .header("Range", "bytes=$fetchStart-")
            .build()

        val call = client.newCall(req)
        activeRangeCall = call
        val resp = call.execute()
        // A server may ignore Range on a later request and send the whole file from byte 0.
        val start = when (resp.code) {
            206 -> parseStartFromContentRange(resp.header("Content-Range")) ?: fetchStart
            200 -> 0L
            else -> {
                val code = resp.code
                resp.close()
                throw IOException("Range request at $fetchStart failed with HTTP $code")
            }
        }
        if (start > targetPos) {
            resp.close()
            throw IOException("Server answered from byte $start when asked for byte $fetchStart")
        }
        val stream = resp.body.byteStream()
        activeRangeResponse = resp
        activeRangeStream = stream
        activeRangePos = start
        stagingBlockIndex = -1L
        stagingBlockFilled = 0

        if (activeRangePos < targetPos) {
            val cache = blockCache
            val drainBuf = ByteArray(16 * 1024)
            while (activeRangePos < targetPos) {
                if (closed || Thread.currentThread().isInterrupted) {
                    throw IOException("Seek to byte $targetPos was cancelled")
                }
                val want = minOf(drainBuf.size.toLong(), targetPos - activeRangePos).toInt()
                val n = stream.read(drainBuf, 0, want)
                if (n <= 0) throw IOException("Unexpected EOF draining to $targetPos")
                if (cache != null) feedBlockAssemblerLocked(activeRangePos, drainBuf, 0, n, cache)
                activeRangePos += n
                recordSpeed(n.toLong())
            }
        }
    }

    private fun feedBlockAssemblerLocked(
        startOffset: Long,
        data: ByteArray,
        dataOffset: Int,
        length: Int,
        cache: BoundedBlockCacheFile
    ) {
        val blockSize = cache.blockSize
        var pos = startOffset
        var srcOff = dataOffset
        var remaining = length

        while (remaining > 0) {
            val bIdx = pos / blockSize
            val inBlock = (pos % blockSize).toInt()

            if (stagingBlockIndex != bIdx) {
                if (inBlock == 0) {
                    stagingBlockIndex = bIdx
                    stagingBlockFilled = 0
                } else {
                    // Mid-block start (not aligned to block start); skip caching partial head
                    val skip = minOf(remaining, blockSize - inBlock)
                    pos += skip
                    srcOff += skip
                    remaining -= skip
                    continue
                }
            }

            if (inBlock != stagingBlockFilled) {
                stagingBlockIndex = -1L
                stagingBlockFilled = 0
                continue
            }

            val copyLen = minOf(remaining, blockSize - stagingBlockFilled)
            System.arraycopy(data, srcOff, blockAssembler, stagingBlockFilled, copyLen)
            stagingBlockFilled += copyLen
            pos += copyLen
            srcOff += copyLen
            remaining -= copyLen

            val isLastFileBlock = totalLength > 0 && (bIdx * blockSize + stagingBlockFilled >= totalLength)
            if (stagingBlockFilled == blockSize || isLastFileBlock) {
                cache.writeBlock(bIdx, blockAssembler, stagingBlockFilled)
                stagingBlockIndex = -1L
                stagingBlockFilled = 0
            }
        }
    }

    private fun cacheBlockSize(): Int = blockCache?.blockSize ?: BoundedBlockCacheFile.DEFAULT_BLOCK_SIZE

    private fun closeActiveRangeStreamLocked() {
        runCatching { activeRangeCall?.cancel() }
        runCatching { activeRangeResponse?.close() }
        activeRangeCall = null
        activeRangeResponse = null
        activeRangeStream = null
        activeRangePos = -1L
        stagingBlockIndex = -1L
        stagingBlockFilled = 0
    }

    private fun executeProbe(url: String, originHost: String?, useRangeProbe: Boolean): Response {
        val builder = buildOriginRequest(url, originHost)
        if (useRangeProbe) {
            builder.header("Range", "bytes=0-${PROBE_BYTES - 1}")
        }
        val call = client.newCall(builder.build())
        probeCall = call
        return call.execute()
    }

    private fun buildOriginRequest(url: String, originHost: String?): Request.Builder {
        val builder = Request.Builder().url(url)
        val headers = request.buildOriginHeaders()
        val targetHost = runCatching { java.net.URI(url).host?.lowercase() }.getOrNull()
        val sameHost = originHost == null || targetHost == null || originHost == targetHost
        headers.forEach { (k, v) ->
            // Avoid sending origin Authorization/Cookie raw header directly to a different signed CDN host
            val sensitive = k.equals("Authorization", ignoreCase = true) || k.equals("Cookie", ignoreCase = true)
            if (!sensitive || sameHost) {
                builder.header(k, v)
            }
        }
        return builder
    }

    private fun recordSpeed(bytes: Long) {
        val now = System.currentTimeMillis()
        speedWindowBytes += bytes
        val elapsed = now - speedWindowStartMs
        if (elapsed >= 700L) {
            val bps = (speedWindowBytes * 1000L) / elapsed
            speedWindowStartMs = now
            speedWindowBytes = 0L
            _stats.value = _stats.value.copy(speedBytesPerSec = bps)
        }
    }

    /** The download is paused on purpose, so no speed is shown and the next measurement starts over. */
    private fun recordIdle() {
        speedWindowStartMs = System.currentTimeMillis()
        speedWindowBytes = 0L
        if (_stats.value.speedBytesPerSec != 0L) {
            _stats.value = _stats.value.copy(speedBytesPerSec = 0L)
        }
    }

    private fun publishStats(bufferedDelta: Long = 0L) {
        val buffered = if (supportsRange) {
            maxOf(bufferedDelta, blockCache?.cachedBytesCount() ?: 0L)
        } else {
            ringCache?.diskBytesUsed() ?: 0L
        }
        val cursor = if (supportsRange) {
            maxOf(activeRangePos, buffered)
        } else {
            ringCache?.bytesWritten ?: 0L
        }
        val complete = if (supportsRange) {
            totalLength > 0 && buffered >= totalLength
        } else {
            ringCache?.isEof ?: false
        }
        _stats.value = _stats.value.copy(
            displayTitle = displayTitle,
            containerFormat = containerFormat,
            supportsRange = supportsRange,
            totalBytes = totalLength,
            bufferedBytes = buffered,
            streamCursorBytes = cursor,
            isBufferingComplete = complete,
            resolvedUrl = resolvedUrl
        )
    }

    private fun updateError(message: String?) {
        _stats.value = _stats.value.copy(errorMessage = message)
    }

    override fun close() {
        if (closed) return
        closed = true
        runCatching { probeCall?.cancel() }
        synchronized(pumpLock) {
            runCatching { sequentialCall?.cancel() }
            runCatching { sequentialThread?.interrupt() }
        }
        rangeIoLock.withLock { closeActiveRangeStreamLocked() }
        runCatching { blockCache?.close() }
        runCatching { ringCache?.close() }
        blockCache = null
        ringCache = null
    }

    companion object {
        private const val PROBE_BYTES = 64 * 1024 // 64 KB
        private const val SMALL_SKIP_DRAIN_BYTES = 256 * 1024L
        private const val MAX_RANGE_RETRIES = 4
        private const val MAX_PUMP_RECONNECTS = 4
        private const val PUMP_IDLE_MS = 50L
        private val CONTENT_RANGE_REGEX = Regex("""bytes\s+(\d+)-(\d+)/(\d+|\*)""", RegexOption.IGNORE_CASE)

        fun parseTotalFromContentRange(header: String?): Long? {
            if (header.isNullOrBlank()) return null
            val totalStr = CONTENT_RANGE_REGEX.find(header)?.groupValues?.getOrNull(3) ?: return null
            return if (totalStr == "*") null else totalStr.toLongOrNull()
        }

        fun parseStartFromContentRange(header: String?): Long? {
            if (header.isNullOrBlank()) return null
            return CONTENT_RANGE_REGEX.find(header)?.groupValues?.getOrNull(1)?.toLongOrNull()
        }

        fun parseEndFromContentRange(header: String?): Long? {
            if (header.isNullOrBlank()) return null
            return CONTENT_RANGE_REGEX.find(header)?.groupValues?.getOrNull(2)?.toLongOrNull()
        }

        private fun readAtMost(stream: InputStream, maxBytes: Int): ByteArray {
            val out = ByteArray(maxBytes)
            var total = 0
            while (total < maxBytes) {
                val n = stream.read(out, total, maxBytes - total)
                if (n <= 0) break
                total += n
            }
            return if (total == maxBytes) out else out.copyOf(total)
        }

        private fun computeSafeRingCapacity(cacheDir: File, desired: Long): Long {
            val usable = runCatching { cacheDir.usableSpace }.getOrDefault(desired * 4)
            val safeCap = (usable * 2L) / 5L // Up to 40% of available cache space
            return minOf(desired, maxOf(32L * 1024 * 1024, safeCap))
        }

        fun purgeStaleCacheFiles(cacheDir: File) {
            runCatching {
                cacheDir.listFiles()?.forEach { file ->
                    if (file.isFile && (file.name.startsWith("stream_range_") || file.name.startsWith("stream_seq_"))) {
                        file.delete()
                    }
                }
            }
        }
    }
}
