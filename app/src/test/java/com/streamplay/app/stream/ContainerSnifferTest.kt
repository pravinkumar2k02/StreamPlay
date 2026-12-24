package com.streamplay.app.stream

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.nio.charset.StandardCharsets

class ContainerSnifferTest {

    @Test
    fun sniffsMkvIgnoringAttachmentAndOctetStream() {
        val header = byteArrayOf(0x1A, 0x45, 0xDF.toByte(), 0xA3.toByte(), 0x9F.toByte(), 0x42, 0x82.toByte()) +
            "matroska".toByteArray(StandardCharsets.US_ASCII)

        val fmt = ContainerSniffer.sniff(
            headerBytes = header,
            contentType = "application/octet-stream",
            fileName = null,
            url = "https://cdn.example.com/api/download?id=9981"
        )
        assertEquals(ContainerFormat.MKV, fmt)
    }

    @Test
    fun sniffsWebmFromEbmlDoctype() {
        val header = byteArrayOf(0x1A, 0x45, 0xDF.toByte(), 0xA3.toByte(), 0x9F.toByte(), 0x42, 0x82.toByte()) +
            "webm".toByteArray(StandardCharsets.US_ASCII)

        val fmt = ContainerSniffer.sniff(header, contentType = "application/octet-stream")
        assertEquals(ContainerFormat.WEBM, fmt)
    }

    @Test
    fun sniffsMp4AndMovFromFtypAtom() {
        val mp4 = byteArrayOf(0x00, 0x00, 0x00, 0x20) + "ftypisom".toByteArray(StandardCharsets.US_ASCII)
        val mov = byteArrayOf(0x00, 0x00, 0x00, 0x14) + "ftypqt  ".toByteArray(StandardCharsets.US_ASCII)

        assertEquals(ContainerFormat.MP4, ContainerSniffer.sniff(mp4, contentType = "application/octet-stream"))
        assertEquals(ContainerFormat.MOV, ContainerSniffer.sniff(mov, contentType = "application/octet-stream"))
    }

    @Test
    fun detectsHtmlLoginPageInsteadOfVideo() {
        val html = "  \n<!DOCTYPE html><html><body>Sign in</body></html>".toByteArray(StandardCharsets.UTF_8)
        assertEquals(ContainerFormat.HTML, ContainerSniffer.sniff(html, url = "https://example.com/video.mkv"))
    }

    @Test
    fun sniffsHlsAndDashManifests() {
        val hls = "#EXTM3U\n#EXT-X-VERSION:3\n".toByteArray(StandardCharsets.UTF_8)
        val dash = "<?xml version=\"1.0\"?><MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\"></MPD>".toByteArray(StandardCharsets.UTF_8)
        assertEquals(ContainerFormat.HLS, ContainerSniffer.sniff(hls))
        assertEquals(ContainerFormat.DASH, ContainerSniffer.sniff(dash))
    }

    @Test
    fun parsesContentDispositionSafely() {
        assertEquals(
            "Movie.2026.1080p.mkv",
            ContainerSniffer.parseContentDispositionFilename("attachment; filename=\"Movie.2026.1080p.mkv\"")
        )
        assertEquals(
            "Anime Ep 01.mkv",
            ContainerSniffer.parseContentDispositionFilename("attachment; filename*=UTF-8''Anime%20Ep%2001.mkv")
        )
        assertEquals(
            "evil.mp4",
            ContainerSniffer.parseContentDispositionFilename("attachment; filename=\"../../evil.mp4\"")
        )
        assertNull(ContainerSniffer.parseContentDispositionFilename("inline"))
    }
}
