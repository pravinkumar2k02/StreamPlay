package com.streamplay.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.streamplay.app.R
import com.streamplay.app.data.ThemeMode

/** The colours of the logo, shared by every highlight in the app. */
object Brand {
    val Amber = Color(0xFFFFA23A)
    val Coral = Color(0xFFFF4F6D)
    val Violet = Color(0xFF8B3DF5)

    val gradient: Brush = Brush.linearGradient(listOf(Amber, Coral, Violet))

    /** A touch deeper than [gradient] so that white labels stay readable on it. */
    val action: Brush = Brush.linearGradient(listOf(Color(0xFFFF7A3D), Color(0xFFF4406C), Color(0xFF9340E8)))
}

private val DarkColors = darkColorScheme(
    primary = Color(0xFFFF5277),
    onPrimary = Color.White,
    primaryContainer = Color(0xFF4A1830),
    onPrimaryContainer = Color(0xFFFFD9DF),
    secondary = Color(0xFFB794FF),
    onSecondary = Color(0xFF230D55),
    secondaryContainer = Color(0xFF322360),
    onSecondaryContainer = Color(0xFFE9DEFF),
    tertiary = Color(0xFFFFB454),
    onTertiary = Color(0xFF3A2200),
    background = Color(0xFF0B0A12),
    onBackground = Color(0xFFF3F1FC),
    surface = Color(0xFF0B0A12),
    onSurface = Color(0xFFF3F1FC),
    surfaceVariant = Color(0xFF211E30),
    onSurfaceVariant = Color(0xFFACA6C3),
    surfaceContainerLowest = Color(0xFF08070E),
    surfaceContainerLow = Color(0xFF121019),
    surfaceContainer = Color(0xFF151321),
    surfaceContainerHigh = Color(0xFF1B1929),
    surfaceContainerHighest = Color(0xFF242134),
    outline = Color(0xFF4A4463),
    outlineVariant = Color(0xFF2A2639),
    error = Color(0xFFFF8A80),
    onError = Color(0xFF410002)
)

private val LightColors = lightColorScheme(
    primary = Color(0xFFDB1F5B),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFFFD9E1),
    onPrimaryContainer = Color(0xFF41001A),
    secondary = Color(0xFF7331DB),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFEBE0FF),
    onSecondaryContainer = Color(0xFF250059),
    tertiary = Color(0xFFB05A00),
    onTertiary = Color.White,
    background = Color(0xFFF8F6FD),
    onBackground = Color(0xFF19152C),
    surface = Color(0xFFF8F6FD),
    onSurface = Color(0xFF19152C),
    surfaceVariant = Color(0xFFEEEBF7),
    onSurfaceVariant = Color(0xFF5F5977),
    surfaceContainerLowest = Color.White,
    surfaceContainerLow = Color.White,
    surfaceContainer = Color(0xFFF1EEF9),
    surfaceContainerHigh = Color.White,
    surfaceContainerHighest = Color(0xFFEAE6F4),
    outline = Color(0xFFBDB6D2),
    outlineVariant = Color(0xFFE4DFF0),
    error = Color(0xFFC62828),
    onError = Color.White
)

private val Jakarta = FontFamily(
    Font(R.font.plus_jakarta_sans_regular, FontWeight.Normal),
    Font(R.font.plus_jakarta_sans_medium, FontWeight.Medium),
    Font(R.font.plus_jakarta_sans_semibold, FontWeight.SemiBold),
    Font(R.font.plus_jakarta_sans_bold, FontWeight.Bold),
    Font(R.font.plus_jakarta_sans_extrabold, FontWeight.ExtraBold)
)

private val AppTypography = Typography().run {
    Typography(
        displayLarge = displayLarge.copy(fontFamily = Jakarta),
        displayMedium = displayMedium.copy(fontFamily = Jakarta),
        displaySmall = displaySmall.copy(fontFamily = Jakarta),
        headlineLarge = headlineLarge.copy(fontFamily = Jakarta),
        headlineMedium = headlineMedium.copy(fontFamily = Jakarta),
        headlineSmall = headlineSmall.copy(fontFamily = Jakarta),
        titleLarge = titleLarge.copy(fontFamily = Jakarta),
        titleMedium = titleMedium.copy(fontFamily = Jakarta),
        titleSmall = titleSmall.copy(fontFamily = Jakarta),
        bodyLarge = bodyLarge.copy(fontFamily = Jakarta),
        bodyMedium = bodyMedium.copy(fontFamily = Jakarta),
        bodySmall = bodySmall.copy(fontFamily = Jakarta),
        labelLarge = labelLarge.copy(fontFamily = Jakarta),
        labelMedium = labelMedium.copy(fontFamily = Jakarta),
        labelSmall = labelSmall.copy(fontFamily = Jakarta)
    )
}

private val AppShapes = Shapes(
    extraSmall = RoundedCornerShape(10.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(22.dp),
    extraLarge = RoundedCornerShape(28.dp)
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
        typography = AppTypography,
        shapes = AppShapes,
        content = content
    )
}
