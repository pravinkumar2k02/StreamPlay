package com.streamplay.app.ui

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.streamplay.app.data.RecentStream
import com.streamplay.app.data.StreamRepository
import com.streamplay.app.data.ThemeMode
import com.streamplay.app.stream.DownloadEndpointSession
import com.streamplay.app.stream.StreamRequest
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.io.File

class MainViewModel(application: Application) : AndroidViewModel(application) {

    private val repository = StreamRepository(application)
    private val cacheFolder = File(application.cacheDir, "stream_cache")

    val recentStreams: StateFlow<List<RecentStream>> = repository.recentStreams
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5000), emptyList())

    val themeMode: StateFlow<ThemeMode> = repository.themeMode
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5000), ThemeMode.DARK)

    private val _cacheBytes = MutableStateFlow(computeCacheSize())
    val cacheBytes: StateFlow<Long> = _cacheBytes.asStateFlow()

    fun setThemeMode(mode: ThemeMode) {
        viewModelScope.launch { repository.setThemeMode(mode) }
    }

    fun removeRecentStream(id: String) {
        viewModelScope.launch { repository.removeStream(id) }
    }

    fun clearHistory() {
        viewModelScope.launch { repository.clearHistory() }
    }

    fun refreshCacheSize() {
        _cacheBytes.value = computeCacheSize()
    }

    fun clearStreamCache() {
        DownloadEndpointSession.purgeStaleCacheFiles(cacheFolder)
        _cacheBytes.value = computeCacheSize()
    }

    fun extractFirstHttpUrl(rawText: String?): String? {
        if (rawText.isNullOrBlank()) return null
        val match = HTTP_URL_REGEX.find(rawText.trim()) ?: return null
        return match.value.trimEnd('.', ',', ')', ']', '"', '\'')
    }

    fun buildStreamRequest(
        url: String,
        title: String? = null,
        authorization: String = "",
        cookie: String = "",
        referer: String = "",
        userAgent: String = StreamRequest.DEFAULT_USER_AGENT,
        allowInsecureTls: Boolean = false
    ): StreamRequest = StreamRequest(
        url = url.trim(),
        title = title?.trim()?.takeIf { it.isNotEmpty() },
        userAgent = userAgent.trim().ifBlank { StreamRequest.DEFAULT_USER_AGENT },
        cookie = cookie.trim().takeIf { it.isNotEmpty() },
        authorization = authorization.trim().takeIf { it.isNotEmpty() },
        referer = referer.trim().takeIf { it.isNotEmpty() },
        allowInsecureTls = allowInsecureTls
    )

    private fun computeCacheSize(): Long {
        if (!cacheFolder.exists()) return 0L
        return cacheFolder.listFiles()?.sumOf { if (it.isFile) it.length() else 0L } ?: 0L
    }

    companion object {
        private val HTTP_URL_REGEX = Regex("""https?://[^\s<>"]+""", RegexOption.IGNORE_CASE)
    }
}
