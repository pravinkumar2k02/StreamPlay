package com.streamplay.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import com.streamplay.app.data.ThemeMode

private val VlcAmber = Color(0xFFFF8C2B)
private val StreamSky = Color(0xFF38BDF8)

private val DarkColors = darkColorScheme(
    primary = VlcAmber,
    onPrimary = Color(0xFF1F1200),
    primaryContainer = Color(0xFF4D2900),
    onPrimaryContainer = Color(0xFFFFDCC2),
    secondary = StreamSky,
    onSecondary = Color(0xFF00283D),
    secondaryContainer = Color(0xFF0B3C58),
    onSecondaryContainer = Color(0xFFC9ECFF),
    background = Color(0xFF0B0F17),
    onBackground = Color(0xFFEAEEF6),
    surface = Color(0xFF121826),
    onSurface = Color(0xFFEAEEF6),
    surfaceVariant = Color(0xFF1C2436),
    onSurfaceVariant = Color(0xFFAAB4C8),
    outline = Color(0xFF33415C),
    error = Color(0xFFFF5C77),
    onError = Color(0xFF2B000A)
)

private val LightColors = lightColorScheme(
    primary = Color(0xFFD96400),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFFFDFC7),
    onPrimaryContainer = Color(0xFF381700),
    secondary = Color(0xFF0284C7),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFD6F0FF),
    onSecondaryContainer = Color(0xFF00263D),
    background = Color(0xFFF6F8FC),
    onBackground = Color(0xFF0F172A),
    surface = Color.White,
    onSurface = Color(0xFF0F172A),
    surfaceVariant = Color(0xFFE9EEF7),
    onSurfaceVariant = Color(0xFF475569),
    outline = Color(0xFFCBD5E1),
    error = Color(0xFFDC2626),
    onError = Color.White
)

@Composable
fun isDarkTheme(mode: ThemeMode): Boolean = when (mode) {
    ThemeMode.DARK -> true
    ThemeMode.LIGHT -> false
    ThemeMode.SYSTEM -> isSystemInDarkTheme()
}

@Composable
fun StreamPlayTheme(
    themeMode: ThemeMode = ThemeMode.DARK,
    content: @Composable () -> Unit
) {
    val dark = isDarkTheme(themeMode)
    MaterialTheme(
        colorScheme = if (dark) DarkColors else LightColors,
        content = content
    )
}
