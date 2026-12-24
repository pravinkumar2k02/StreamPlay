package com.streamplay.app.stream

import java.net.URLDecoder
import java.nio.charset.StandardCharsets

enum class ContainerFormat(
    val label: String,
    val mimeType: String,
    val extension: String,
    val isAdaptiveManifest: Boolean = false
) {
    MKV("MKV", "video/x-matroska", "mkv"),
    WEBM("WebM", "video/webm", "webm"),
    MP4("MP4", "video/mp4", "mp4"),
    MOV("MOV", "video/quicktime", "mov"),
    AVI("AVI", "video/x-msvideo", "avi"),
    FLV("FLV", "video/x-flv", "flv"),
    MPEG_TS("MPEG-TS", "video/mp2t", "ts"),
    OGG("Ogg", "video/ogg", "ogg"),
    HLS("HLS", "application/x-mpegURL", "m3u8", isAdaptiveManifest = true),
    DASH("DASH", "application/dash+xml", "mpd", isAdaptiveManifest = true),
    HTML("HTML Page", "text/html", "html"),
    UNKNOWN("Video", "video/mp4", "mp4")
}

object ContainerSniffer {

    private val filenameStarRegex = Regex("""filename\*\s*=\s*(?:UTF-8''|utf-8'')([^;\r\n]+)""")
    private val filenameQuotedRegex = Regex("""filename\s*=\s*"([^"\r\n]+)"""")
    private val filenameBareRegex = Regex("""filename\s*=\s*([^;\r\n]+)""")

    fun parseContentDispositionFilename(header: String?): String? {
        if (header.isNullOrBlank()) return null
        val raw = filenameStarRegex.find(header)?.groupValues?.getOrNull(1)?.let { encoded ->
            runCatching { URLDecoder.decode(encoded.trim().trim('"'), StandardCharsets.UTF_8.name()) }.getOrNull()
        }
            ?: filenameQuotedRegex.find(header)?.groupValues?.getOrNull(1)
            ?: filenameBareRegex.find(header)?.groupValues?.getOrNull(1)?.trim()?.trim('"')
            ?: return null

        val clean = raw.substringAfterLast('/').substringAfterLast('\\').trim()
        return clean.takeIf { it.isNotBlank() && it != "." && it != ".." }
    }

    fun extractUrlFileName(url: String?): String? {
        if (url.isNullOrBlank()) return null
        val withoutQuery = url.substringBefore('#').substringBefore('?')
        val lastSegment = withoutQuery.trimEnd('/').substringAfterLast('/')
        if (lastSegment.isBlank()) return null
        val decoded = runCatching {
            URLDecoder.decode(lastSegment, StandardCharsets.UTF_8.name())
        }.getOrElse { lastSegment }
        return decoded.takeIf { it.contains('.') && it.length <= 180 }
    }

    fun sniff(
        headerBytes: ByteArray,
        length: Int = headerBytes.size,
        contentType: String? = null,
        fileName: String? = null,
        url: String? = null
    ): ContainerFormat {
        val len = minOf(length, headerBytes.size)
        if (len > 0) {
            sniffByMagicBytes(headerBytes, len)?.let { return it }
        }

        // Ignore generic download content-types like application/octet-stream
        val normalizedCt = contentType?.substringBefore(';')?.trim()?.lowercase()
        when (normalizedCt) {
            "video/x-matroska", "application/x-matroska" -> return ContainerFormat.MKV
            "video/webm" -> return ContainerFormat.WEBM
            "video/mp4", "video/m4v" -> return ContainerFormat.MP4
            "video/quicktime" -> return ContainerFormat.MOV
            "video/x-msvideo", "video/avi" -> return ContainerFormat.AVI
            "video/x-flv" -> return ContainerFormat.FLV
            "video/mp2t" -> return ContainerFormat.MPEG_TS
            "video/ogg", "application/ogg" -> return ContainerFormat.OGG
            "application/vnd.apple.mpegurl", "application/x-mpegurl" -> return ContainerFormat.HLS
            "application/dash+xml" -> return ContainerFormat.DASH
            "text/html", "application/xhtml+xml" -> return ContainerFormat.HTML
        }

        val nameHint = (fileName ?: extractUrlFileName(url))?.lowercase() ?: ""
        return when {
            nameHint.endsWith(".mkv") -> ContainerFormat.MKV
            nameHint.endsWith(".webm") -> ContainerFormat.WEBM
            nameHint.endsWith(".mp4") || nameHint.endsWith(".m4v") -> ContainerFormat.MP4
            nameHint.endsWith(".mov") -> ContainerFormat.MOV
            nameHint.endsWith(".avi") -> ContainerFormat.AVI
            nameHint.endsWith(".flv") -> ContainerFormat.FLV
            nameHint.endsWith(".ts") || nameHint.endsWith(".m2ts") -> ContainerFormat.MPEG_TS
            nameHint.endsWith(".ogv") || nameHint.endsWith(".ogg") -> ContainerFormat.OGG
            nameHint.endsWith(".m3u8") -> ContainerFormat.HLS
            nameHint.endsWith(".mpd") -> ContainerFormat.DASH
            else -> ContainerFormat.UNKNOWN
        }
    }

    private fun sniffByMagicBytes(bytes: ByteArray, len: Int): ContainerFormat? {
        // EBML header (Matroska / WebM): 1A 45 DF A3
        if (len >= 4 &&
            bytes[0] == 0x1A.toByte() &&
            bytes[1] == 0x45.toByte() &&
            bytes[2] == 0xDF.toByte() &&
            bytes[3] == 0xA3.toByte()
        ) {
            val headerAscii = String(bytes, 0, minOf(len, 128), StandardCharsets.ISO_8859_1).lowercase()
            return if ("webm" in headerAscii && "matroska" !in headerAscii) {
                ContainerFormat.WEBM
            } else {
                ContainerFormat.MKV
            }
        }

        // ISO Base Media File Format (MP4 / MOV): ....ftyp
        if (len >= 12 &&
            bytes[4] == 'f'.code.toByte() &&
            bytes[5] == 't'.code.toByte() &&
            bytes[6] == 'y'.code.toByte() &&
            bytes[7] == 'p'.code.toByte()
        ) {
            val brand = String(bytes, 8, 4, StandardCharsets.US_ASCII)
            return if (brand == "qt  ") ContainerFormat.MOV else ContainerFormat.MP4
        }

        // AVI: RIFF....AVI 
        if (len >= 12 &&
            bytes[0] == 'R'.code.toByte() && bytes[1] == 'I'.code.toByte() &&
            bytes[2] == 'F'.code.toByte() && bytes[3] == 'F'.code.toByte() &&
            bytes[8] == 'A'.code.toByte() && bytes[9] == 'V'.code.toByte() &&
            bytes[10] == 'I'.code.toByte() && bytes[11] == ' '.code.toByte()
        ) {
            return ContainerFormat.AVI
        }

        // FLV
        if (len >= 3 &&
            bytes[0] == 'F'.code.toByte() &&
            bytes[1] == 'L'.code.toByte() &&
            bytes[2] == 'V'.code.toByte()
        ) {
            return ContainerFormat.FLV
        }

        // OGG
        if (len >= 4 &&
            bytes[0] == 'O'.code.toByte() && bytes[1] == 'g'.code.toByte() &&
            bytes[2] == 'g'.code.toByte() && bytes[3] == 'S'.code.toByte()
        ) {
            return ContainerFormat.OGG
        }

        // MPEG-TS sync byte 0x47 at 0 and 188
        if (len >= 189 && bytes[0] == 0x47.toByte() && bytes[188] == 0x47.toByte()) {
            return ContainerFormat.MPEG_TS
        }

        // Text manifests & HTML error pages
        val textPrefix = String(bytes, 0, minOf(len, 512), StandardCharsets.UTF_8).trimStart('\uFEFF', ' ', '\t', '\r', '\n')
        val lower = textPrefix.lowercase()
        if (lower.startsWith("#extm3u")) return ContainerFormat.HLS
        if (lower.startsWith("<?xml") && "<mpd" in lower || lower.startsWith("<mpd")) return ContainerFormat.DASH
        if (lower.startsWith("<!doctype html") || lower.startsWith("<html") || lower.startsWith("<head") || lower.startsWith("<script")) {
            return ContainerFormat.HTML
        }

        return null
    }
}
