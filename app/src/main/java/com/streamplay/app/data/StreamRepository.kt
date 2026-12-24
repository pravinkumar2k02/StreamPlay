package com.streamplay.app.data

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.streamplay.app.stream.ContainerFormat
import com.streamplay.app.stream.StreamRequest
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

private val Context.dataStore by preferencesDataStore(name = "streamplay_prefs")

@Serializable
enum class ThemeMode { SYSTEM, DARK, LIGHT }

@Serializable
data class RecentStream(
    val id: String,
    val request: StreamRequest,
    val displayTitle: String,
    val containerLabel: String = ContainerFormat.UNKNOWN.label,
    val lastPositionMs: Long = 0L,
    val durationMs: Long = 0L,
    val lastPlayedEpochMs: Long = System.currentTimeMillis()
)

class StreamRepository(private val context: Context) {

    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    val recentStreams: Flow<List<RecentStream>> = context.dataStore.data.map { prefs ->
        val raw = prefs[KEY_RECENTS] ?: return@map emptyList()
        runCatching { json.decodeFromString<List<RecentStream>>(raw) }
            .getOrDefault(emptyList())
            .sortedByDescending { it.lastPlayedEpochMs }
    }

    val themeMode: Flow<ThemeMode> = context.dataStore.data.map { prefs ->
        val raw = prefs[KEY_THEME] ?: ThemeMode.DARK.name
        runCatching { ThemeMode.valueOf(raw) }.getOrDefault(ThemeMode.DARK)
    }

    suspend fun setThemeMode(mode: ThemeMode) {
        context.dataStore.edit { prefs ->
            prefs[KEY_THEME] = mode.name
        }
    }

    suspend fun saveOrUpdateStream(entry: RecentStream) {
        context.dataStore.edit { prefs ->
            val current = prefs[KEY_RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentStream>>(it) }.getOrDefault(emptyList())
            }.orEmpty().toMutableList()

            val idx = current.indexOfFirst { it.id == entry.id || it.request.url == entry.request.url }
            if (idx >= 0) {
                val existing = current[idx]
                current[idx] = entry.copy(
                    id = existing.id,
                    lastPositionMs = if (entry.lastPositionMs > 0L) entry.lastPositionMs else existing.lastPositionMs,
                    durationMs = if (entry.durationMs > 0L) entry.durationMs else existing.durationMs
                )
            } else {
                current.add(0, entry)
            }
            val trimmed = current.sortedByDescending { it.lastPlayedEpochMs }.take(MAX_RECENTS)
            prefs[KEY_RECENTS] = json.encodeToString(trimmed)
        }
    }

    suspend fun updatePlaybackProgress(url: String, displayTitle: String, containerLabel: String, positionMs: Long, durationMs: Long) {
        context.dataStore.edit { prefs ->
            val current = prefs[KEY_RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentStream>>(it) }.getOrDefault(emptyList())
            }.orEmpty().toMutableList()

            val idx = current.indexOfFirst { it.request.url == url }
            if (idx >= 0) {
                val old = current[idx]
                current[idx] = old.copy(
                    displayTitle = displayTitle.ifBlank { old.displayTitle },
                    containerLabel = containerLabel.ifBlank { old.containerLabel },
                    lastPositionMs = positionMs,
                    durationMs = if (durationMs > 0L) durationMs else old.durationMs,
                    lastPlayedEpochMs = System.currentTimeMillis()
                )
                prefs[KEY_RECENTS] = json.encodeToString(current)
            }
        }
    }

    suspend fun removeStream(id: String) {
        context.dataStore.edit { prefs ->
            val current = prefs[KEY_RECENTS]?.let {
                runCatching { json.decodeFromString<List<RecentStream>>(it) }.getOrDefault(emptyList())
            }.orEmpty()
            val updated = current.filterNot { it.id == id }
            prefs[KEY_RECENTS] = json.encodeToString(updated)
        }
    }

    suspend fun clearHistory() {
        context.dataStore.edit { prefs ->
            prefs.remove(KEY_RECENTS)
        }
    }

    companion object {
        private val KEY_RECENTS = stringPreferencesKey("recent_streams_v1")
        private val KEY_THEME = stringPreferencesKey("theme_mode_v1")
        private const val MAX_RECENTS = 30
    }
}
