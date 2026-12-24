package com.streamplay.app.stream

import java.io.BufferedReader
import java.io.Closeable
import java.io.InputStreamReader
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * Optional loopback HTTP/1.1 bridge on 127.0.0.1 for "Open in external player"
 * so external apps can stream from [DownloadEndpointSession] with clean inline headers,
 * sniffed MKV/MP4 MIME type, and ephemeral caching.
 */
class LocalStreamHttpBridge(
    private val session: DownloadEndpointSession
) : Closeable {

    @Volatile
    var port: Int = 0
        private set

    @Volatile
    private var serverSocket: ServerSocket? = null
    private var executor: ExecutorService? = null
    private val clients = ConcurrentHashMap.newKeySet<Socket>()

    @Synchronized
    fun start(): Int {
        if (port > 0) return port
        session.ensureInitialized()
        val pool = Executors.newCachedThreadPool()
        executor = pool
        val bound = CountDownLatch(1)

        pool.execute {
            val server = ServerSocket(0, 16, InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1)))
            serverSocket = server
            port = server.localPort
            bound.countDown()
            try {
                while (!server.isClosed) {
                    val socket = server.accept()
                    clients.add(socket)
                    pool.execute { handleClient(socket) }
                }
            } catch (_: Exception) {
                // Closed normally
            }
        }
        bound.await(3, TimeUnit.SECONDS)
        return port
    }

    fun getStreamUrl(): String {
        val p = start()
        val ext = session.containerFormat.extension
        return "http://127.0.0.1:$p/stream.$ext"
    }

    private fun handleClient(socket: Socket) {
        try {
            socket.use { s ->
                s.soTimeout = 15_000
                val reader = BufferedReader(InputStreamReader(s.getInputStream(), StandardCharsets.UTF_8))
                val requestLine = reader.readLine() ?: return
                val parts = requestLine.split(" ")
                val method = parts.getOrNull(0) ?: return
                val out = s.getOutputStream()

                if (method != "GET" && method != "HEAD") {
                    sendStatus(out, 405, "Method Not Allowed")
                    return
                }

                var rangeHeader: String? = null
                for (i in 0 until 100) {
                    val line = reader.readLine()
                    if (line.isNullOrBlank()) break
                    if (line.startsWith("range:", ignoreCase = true)) {
                        rangeHeader = line.substring(6).trim()
                    }
                }

                val total = session.totalLength
                val mime = session.containerFormat.mimeType

                if (session.supportsRange && total > 0L) {
                    val range = parseRange(rangeHeader, total)
                    if (range == null) {
                        out.write(
                            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */$total\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                .toByteArray(StandardCharsets.UTF_8)
                        )
                        out.flush()
                        return
                    }
                    val headers = buildString {
                        if (range.second) {
                            append("HTTP/1.1 206 Partial Content\r\n")
                            append("Content-Range: bytes ${range.first.first}-${range.first.last}/$total\r\n")
                        } else {
                            append("HTTP/1.1 200 OK\r\n")
                        }
                        append("Content-Type: $mime\r\n")
                        append("Content-Length: ${range.first.last - range.first.first + 1}\r\n")
                        append("Accept-Ranges: bytes\r\n")
                        append("Content-Disposition: inline\r\n")
                        append("Connection: close\r\n\r\n")
                    }
                    out.write(headers.toByteArray(StandardCharsets.UTF_8))
                    out.flush()
                    if (method == "HEAD") return

                    streamBytes(out, range.first.first, range.first.last - range.first.first + 1)
                } else {
                    val headers = buildString {
                        append("HTTP/1.1 200 OK\r\n")
                        append("Content-Type: $mime\r\n")
                        if (total > 0L) append("Content-Length: $total\r\n")
                        append("Accept-Ranges: none\r\n")
                        append("Content-Disposition: inline\r\n")
                        append("Connection: close\r\n\r\n")
                    }
                    out.write(headers.toByteArray(StandardCharsets.UTF_8))
                    out.flush()
                    if (method == "HEAD") return

                    streamBytes(out, 0L, if (total > 0L) total else Long.MAX_VALUE)
                }
            }
        } catch (_: Exception) {
            // Client disconnected on seek/close
        } finally {
            clients.remove(socket)
        }
    }

    private fun streamBytes(out: OutputStream, start: Long, length: Long) {
        val buf = ByteArray(64 * 1024)
        var pos = start
        var remaining = length
        while (remaining > 0 && !Thread.currentThread().isInterrupted) {
            val want = minOf(buf.size.toLong(), remaining).toInt()
            val n = session.readAt(pos, buf, 0, want)
            if (n <= 0) break
            out.write(buf, 0, n)
            pos += n
            remaining -= n
        }
        out.flush()
    }

    private fun parseRange(header: String?, total: Long): Pair<LongRange, Boolean>? {
        if (header.isNullOrBlank() || !header.startsWith("bytes=", ignoreCase = true)) {
            return Pair(0L..(total - 1), false)
        }
        val spec = header.substring(6).substringBefore(',').trim()
        val dash = spec.indexOf('-')
        if (dash < 0) return Pair(0L..(total - 1), false)
        val firstStr = spec.substring(0, dash).trim()
        val lastStr = spec.substring(dash + 1).trim()
        if (firstStr.isEmpty()) {
            val suffix = lastStr.toLongOrNull() ?: return null
            if (suffix <= 0) return null
            val start = maxOf(0L, total - suffix)
            return Pair(start..(total - 1), true)
        }
        val start = firstStr.toLongOrNull() ?: return null
        val end = if (lastStr.isEmpty()) total - 1 else (lastStr.toLongOrNull() ?: return null)
        if (start < 0 || start >= total || start > end) return null
        return Pair(start..minOf(end, total - 1), true)
    }

    private fun sendStatus(out: OutputStream, code: Int, message: String) {
        out.write(
            "HTTP/1.1 $code $message\r\nContent-Type: text/plain\r\nContent-Length: ${message.length}\r\nConnection: close\r\n\r\n$message"
                .toByteArray(StandardCharsets.UTF_8)
        )
        out.flush()
    }

    override fun close() {
        runCatching { serverSocket?.close() }
        serverSocket = null
        clients.forEach { runCatching { it.close() } }
        clients.clear()
        executor?.shutdownNow()
        executor = null
    }
}
