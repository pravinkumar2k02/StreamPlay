package com.streamplay.app.stream

import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import okhttp3.Request
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.util.concurrent.atomic.AtomicInteger

class DownloadEndpointSessionIntegrationTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    private lateinit var server: MockWebServer

    @Before
    fun setUp() {
        server = MockWebServer()
        server.start()
    }

    @After
    fun tearDown() {
        server.close()
    }

    private fun makeSyntheticMkvPayload(size: Int): ByteArray {
        val data = ByteArray(size) { i -> ((i * 31 + 7) and 0xFF).toByte() }
        val sig = byteArrayOf(0x1A, 0x45, 0xDF.toByte(), 0xA3.toByte(), 0x9F.toByte(), 0x42, 0x82.toByte()) +
            "matroska".toByteArray(StandardCharsets.US_ASCII)
        System.arraycopy(sig, 0, data, 0, sig.size)
        return data
    }

    private fun makeSyntheticMp4Payload(size: Int): ByteArray {
        val data = ByteArray(size) { i -> ((i * 17 + 3) and 0xFF).toByte() }
        val sig = byteArrayOf(0x00, 0x00, 0x00, 0x20) + "ftypisom".toByteArray(StandardCharsets.US_ASCII)
        System.arraycopy(sig, 0, data, 0, sig.size)
        return data
    }

    @Test
    fun streamsNoRange200DownloadEndpointWithAttachmentAndOctetStreamAndAllowsCachedRewind() {
        val payload = makeSyntheticMkvPayload(300_000)
        val requestCount = AtomicInteger(0)

        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                requestCount.incrementAndGet()
                // Verify StreamPlay never uses HEAD on download endpoints
                if (request.method == "HEAD") {
                    return MockResponse.Builder().code(405).build()
                }
                // Classic download endpoint: ignores Range header, always sends 200 + attachment + octet-stream
                return MockResponse.Builder()
                    .code(200)
                    .setHeader("Content-Type", "application/octet-stream")
                    .setHeader("Content-Disposition", "attachment; filename=\"Sample.Episode.mkv\"")
                    .setHeader("Content-Length", payload.size)
                    .body(Buffer().write(payload))
                    .build()
            }
        }

        val url = server.url("/api/download?fileId=1234").toString()
        val session = DownloadEndpointSession(StreamRequest(url = url), tempFolder.root)
        try {
            session.ensureInitialized()
            assertFalse(session.supportsRange)
            assertEquals(ContainerFormat.MKV, session.containerFormat)
            assertEquals("Sample.Episode.mkv", session.displayTitle)
            assertEquals(payload.size.toLong(), session.totalLength)

            // Read full stream sequentially
            val collected = ByteArrayOutputStream()
            val buf = ByteArray(32_768)
            var pos = 0L
            while (pos < payload.size) {
                val n = session.readAt(pos, buf, 0, buf.size)
                assertTrue(n > 0)
                collected.write(buf, 0, n)
                pos += n
            }
            assertArrayEquals(payload, collected.toByteArray())

            // Rewind (-10s equivalent) to offset 1024 must succeed straight from cache with ZERO new HTTP requests!
            val rewindBuf = ByteArray(4096)
            val rewRead = session.readAt(1024L, rewindBuf, 0, rewindBuf.size)
            assertEquals(4096, rewRead)
            assertArrayEquals(payload.copyOfRange(1024, 5120), rewindBuf)
            assertEquals(1, requestCount.get())
        } finally {
            session.close()
        }
        assertEquals(0, tempFolder.root.listFiles()?.count { it.name.startsWith("stream_") } ?: 0)
    }

    @Test
    fun streamsRange206EndpointAcrossRedirectsAndCookiesAndSupportsTailSeek() {
        val payload = makeSyntheticMp4Payload(600_000)

        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                if (request.method == "HEAD") {
                    return MockResponse.Builder().code(403).build()
                }
                if (request.target.startsWith("/download")) {
                    return MockResponse.Builder()
                        .code(302)
                        .setHeader("Set-Cookie", "dl_token=valid99; Path=/")
                        .setHeader("Location", "/cdn/blob?id=55")
                        .build()
                }
                if (request.target.startsWith("/cdn/blob")) {
                    val cookie = request.headers["Cookie"].orEmpty()
                    if (!cookie.contains("dl_token=valid99")) {
                        return MockResponse.Builder().code(403).body("Missing cookie").build()
                    }
                    val range = request.headers["Range"]
                    if (range != null && range.startsWith("bytes=")) {
                        val spec = range.removePrefix("bytes=")
                        val start = spec.substringBefore('-').toInt()
                        val endStr = spec.substringAfter('-')
                        val end = if (endStr.isEmpty()) payload.size - 1 else minOf(payload.size - 1, endStr.toInt())
                        val slice = payload.copyOfRange(start, end + 1)
                        return MockResponse.Builder()
                            .code(206)
                            .setHeader("Content-Type", "application/octet-stream")
                            .setHeader("Content-Disposition", "attachment; filename=\"movie.mp4\"")
                            .setHeader("Accept-Ranges", "bytes")
                            .setHeader("Content-Range", "bytes $start-$end/${payload.size}")
                            .setHeader("Content-Length", slice.size)
                            .body(Buffer().write(slice))
                            .build()
                    }
                    return MockResponse.Builder()
                        .code(200)
                        .setHeader("Content-Length", payload.size)
                        .body(Buffer().write(payload))
                        .build()
                }
                return MockResponse.Builder().code(404).build()
            }
        }

        val url = server.url("/download?id=55").toString()
        val session = DownloadEndpointSession(StreamRequest(url = url), tempFolder.root)
        try {
            session.ensureInitialized()
            assertTrue(session.supportsRange)
            assertEquals(ContainerFormat.MP4, session.containerFormat)
            assertEquals("movie.mp4", session.displayTitle)
            assertEquals(payload.size.toLong(), session.totalLength)

            // Simulate jumping straight to MP4 moov atom near EOF (offset 580_000)
            val tailOffset = 580_000L
            val tailWant = 16_384
            val tailOut = ByteArray(tailWant)
            var got = 0
            while (got < tailWant) {
                val n = session.readAt(tailOffset + got, tailOut, got, tailWant - got)
                assertTrue(n > 0)
                got += n
            }
            assertArrayEquals(payload.copyOfRange(580_000, 580_000 + tailWant), tailOut)
        } finally {
            session.close()
        }
    }

    @Test
    fun retriesWithoutRangeWhenEndpointRejectsRangeWith501() {
        val payload = makeSyntheticMkvPayload(120_000)

        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                if (request.headers["Range"] != null) {
                    return MockResponse.Builder().code(501).build()
                }
                return MockResponse.Builder()
                    .code(200)
                    .setHeader("Content-Type", "application/octet-stream")
                    .setHeader("Content-Length", payload.size)
                    .body(Buffer().write(payload))
                    .build()
            }
        }

        val session = DownloadEndpointSession(
            StreamRequest(url = server.url("/stream").toString()),
            tempFolder.root
        )
        try {
            session.ensureInitialized()
            assertFalse(session.supportsRange)
            assertEquals(ContainerFormat.MKV, session.containerFormat)

            val out = ByteArray(4096)
            val n = session.readAt(10_000L, out, 0, out.size)
            assertEquals(4096, n)
            assertArrayEquals(payload.copyOfRange(10_000, 14_096), out)
        } finally {
            session.close()
        }
    }

    /** A classic download endpoint: ignores Range and always sends the whole file from the start. */
    private fun serveWithoutRanges(payload: ByteArray, requestCount: AtomicInteger) {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                requestCount.incrementAndGet()
                return MockResponse.Builder()
                    .code(200)
                    .setHeader("Content-Type", "application/octet-stream")
                    .setHeader("Content-Length", payload.size)
                    .body(Buffer().write(payload))
                    .build()
            }
        }
    }

    private fun DownloadEndpointSession.readFully(position: Long, length: Int): ByteArray {
        val out = ByteArray(length)
        var got = 0
        while (got < length) {
            val n = readAt(position + got, out, got, minOf(32_768, length - got))
            assertTrue("Stream ended at byte ${position + got}", n > 0)
            got += n
        }
        return out
    }

    private fun noRangeSession(url: String, ringBytes: Long) = DownloadEndpointSession(
        StreamRequest(url = url),
        tempFolder.root,
        ringCapacityBytes = ringBytes
    )

    @Test(timeout = 60_000)
    fun slowReaderIsNeverOvertakenByADownloadThatCannotSeek() {
        val payload = makeSyntheticMkvPayload(8 * MB)
        val requests = AtomicInteger(0)
        serveWithoutRanges(payload, requests)

        val session = noRangeSession(server.url("/dl").toString(), ringBytes = 1L * MB)
        try {
            session.ensureInitialized()
            // The player is still starting up while the network delivers far faster than it plays.
            Thread.sleep(1_500)
            assertArrayEquals(payload, session.readFully(0L, payload.size))
            assertEquals(1, requests.get())
        } finally {
            session.close()
        }
    }

    @Test(timeout = 60_000)
    fun readingBehindTheBufferDownloadsTheFileAgain() {
        val payload = makeSyntheticMp4Payload(8 * MB)
        val requests = AtomicInteger(0)
        serveWithoutRanges(payload, requests)

        val session = noRangeSession(server.url("/dl").toString(), ringBytes = 1L * MB)
        try {
            // An MP4 with its index at the end makes the player jump there and then come back.
            assertArrayEquals(
                payload.copyOfRange(8 * MB - 4_096, 8 * MB),
                session.readFully(8L * MB - 4_096, 4_096)
            )
            assertArrayEquals(
                payload.copyOfRange(5 * MB / 2, 5 * MB / 2 + MB),
                session.readFully(5L * MB / 2, MB)
            )
            assertEquals(2, requests.get())
        } finally {
            session.close()
        }
    }

    @Test(timeout = 60_000)
    fun aFileThatFitsTheBufferDownloadsWithoutWaitingForTheReader() {
        val payload = makeSyntheticMkvPayload(3 * MB)
        serveWithoutRanges(payload, AtomicInteger(0))

        val session = noRangeSession(server.url("/dl").toString(), ringBytes = 4L * MB)
        try {
            session.ensureInitialized()
            val deadline = System.currentTimeMillis() + 10_000
            while (!session.stats.value.isBufferingComplete && System.currentTimeMillis() < deadline) {
                Thread.sleep(20)
            }
            assertTrue(session.stats.value.isBufferingComplete)
        } finally {
            session.close()
        }
    }

    @Test(timeout = 60_000)
    fun aDroppedDownloadThatCannotSeekIsResumed() {
        val payload = makeSyntheticMkvPayload(MB)
        DroppingServer(payload, step = payload.size / 2).use { dropping ->
            val session = noRangeSession(dropping.url, ringBytes = 4L * MB)
            try {
                assertArrayEquals(payload, session.readFully(0L, payload.size))
                assertEquals(2, dropping.requests.get())
            } finally {
                session.close()
            }
        }
    }

    @Test(timeout = 60_000)
    fun aConnectionThatKeepsDroppingIsRetriedAsLongAsItGetsFurther() {
        val payload = makeSyntheticMkvPayload(MB)
        DroppingServer(payload, step = payload.size / 8).use { dropping ->
            val session = noRangeSession(dropping.url, ringBytes = 4L * MB)
            try {
                assertArrayEquals(payload, session.readFully(0L, payload.size))
                assertEquals(8, dropping.requests.get())
            } finally {
                session.close()
            }
        }
    }

    @Test(timeout = 60_000)
    fun aWholeFileAnswerToALaterRangeRequestIsReadFromTheStart() {
        val payload = makeSyntheticMp4Payload(2 * MB)
        val requests = AtomicInteger(0)
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                // Only the first request is honoured as a Range request.
                if (requests.incrementAndGet() == 1) {
                    val slice = payload.copyOfRange(0, 65_536)
                    return MockResponse.Builder()
                        .code(206)
                        .setHeader("Content-Range", "bytes 0-65535/${payload.size}")
                        .setHeader("Content-Length", slice.size)
                        .body(Buffer().write(slice))
                        .build()
                }
                return MockResponse.Builder()
                    .code(200)
                    .setHeader("Content-Length", payload.size)
                    .body(Buffer().write(payload))
                    .build()
            }
        }

        val session = DownloadEndpointSession(StreamRequest(url = server.url("/dl").toString()), tempFolder.root)
        try {
            session.ensureInitialized()
            assertTrue(session.supportsRange)
            assertArrayEquals(
                payload.copyOfRange(1_500_000, 1_500_000 + 16_384),
                session.readFully(1_500_000L, 16_384)
            )
        } finally {
            session.close()
        }
    }

    /** Has no Range support, and the n-th reply hangs up after n times [step] bytes. */
    private class DroppingServer(private val payload: ByteArray, private val step: Int) : Closeable {
        private val socket = ServerSocket(0, 10, InetAddress.getByName("127.0.0.1"))
        val requests = AtomicInteger(0)
        val url: String get() = "http://127.0.0.1:${socket.localPort}/download"

        init {
            Thread {
                while (!socket.isClosed) {
                    val client = runCatching { socket.accept() }.getOrNull() ?: break
                    runCatching { client.use { answer(it) } }
                }
            }.apply { isDaemon = true }.start()
        }

        private fun answer(client: Socket) {
            val reader = client.getInputStream().bufferedReader(StandardCharsets.ISO_8859_1)
            while (!reader.readLine().isNullOrEmpty()) {
                // Skip the request headers.
            }
            val length = minOf(payload.size, requests.incrementAndGet() * step)
            val out = client.getOutputStream()
            val head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n" +
                "Content-Length: ${payload.size}\r\nConnection: close\r\n\r\n"
            out.write(head.toByteArray(StandardCharsets.US_ASCII))
            out.write(payload, 0, length)
            out.flush()
        }

        override fun close() = socket.close()
    }

    private companion object {
        const val MB = 1024 * 1024
    }

    @Test
    fun rejectsHtmlLoginPageWithFriendlyError() {
        server.enqueue(
            MockResponse.Builder()
                .code(200)
                .setHeader("Content-Type", "text/html")
                .body("<!DOCTYPE html><html><body>Please sign in</body></html>")
                .build()
        )
        val session = DownloadEndpointSession(
            StreamRequest(url = server.url("/download/secret.mkv").toString()),
            tempFolder.root
        )
        try {
            session.ensureInitialized()
            fail("Expected StreamOpenException for HTML page")
        } catch (e: StreamOpenException) {
            assertTrue(e.isHtmlResponse)
        } finally {
            session.close()
        }
    }

    @Test
    fun localStreamHttpBridgeServesCleanInlineMkvForExternalPlayers() {
        val payload = makeSyntheticMkvPayload(90_000)
        server.enqueue(
            MockResponse.Builder()
                .code(200)
                .setHeader("Content-Type", "application/octet-stream")
                .setHeader("Content-Disposition", "attachment; filename=\"video.mkv\"")
                .setHeader("Content-Length", payload.size)
                .body(Buffer().write(payload))
                .build()
        )

        val session = DownloadEndpointSession(
            StreamRequest(url = server.url("/dl").toString()),
            tempFolder.root
        )
        val bridge = LocalStreamHttpBridge(session)
        try {
            val localUrl = bridge.getStreamUrl()
            assertTrue(localUrl.startsWith("http://127.0.0.1:"))
            assertTrue(localUrl.endsWith("/stream.mkv"))

            val resp = OkHttpClient().newCall(Request.Builder().url(localUrl).build()).execute()
            assertEquals(200, resp.code)
            assertEquals("video/x-matroska", resp.header("Content-Type"))
            assertEquals("inline", resp.header("Content-Disposition"))
            val bodyBytes = resp.body.bytes()
            assertArrayEquals(payload, bodyBytes)
            resp.close()
        } finally {
            bridge.close()
            session.close()
        }
    }
}
