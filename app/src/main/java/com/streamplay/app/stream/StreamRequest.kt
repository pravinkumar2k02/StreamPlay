package com.streamplay.app.stream

import kotlinx.serialization.Serializable
import java.net.URI

@Serializable
data class StreamRequest(
    val url: String,
    val title: String? = null,
    val userAgent: String = DEFAULT_USER_AGENT,
    val cookie: String? = null,
    val authorization: String? = null,
    val referer: String? = null,
    val extraHeaders: Map<String, String> = emptyMap(),
    val allowInsecureTls: Boolean = false
) {
    fun buildOriginHeaders(): Map<String, String> = buildMap {
        if (userAgent.isNotBlank()) put("User-Agent", userAgent.trim())
        referer?.takeIf { it.isNotBlank() }?.let { put("Referer", it.trim()) }
        cookie?.takeIf { it.isNotBlank() }?.let { put("Cookie", it.trim()) }
        authorization?.takeIf { it.isNotBlank() }?.let { put("Authorization", it.trim()) }
        extraHeaders.forEach { (k, v) ->
            if (k.isNotBlank() && v.isNotBlank()) put(k.trim(), v.trim())
        }
    }

    fun originHost(): String? = runCatching { URI(url).host?.lowercase() }.getOrNull()

    companion object {
        const val DEFAULT_USER_AGENT =
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
    }
}
