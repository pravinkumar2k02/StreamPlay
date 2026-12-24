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
