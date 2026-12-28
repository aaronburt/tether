package dev.tether.app

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

data class Extras(
    val deck: Color,
    val onDeck: Color,
    val dim: Color,
    val side: Color,
    val cord: Color,
)

private val light = Extras(
    deck = Color(0xFF12263A),
    onDeck = Color(0xFFF4F6F8),
    dim = Color(0xFFA9BCCF),
    side = Color(0xFFF4F6F8),
    cord = Color(0xFFE5622E),
)

private val dark = light.copy(
    deck = Color(0xFF1A3048),
    onDeck = Color(0xFFEDF1F5),
    side = Color(0xFF202932),
)

val LocalExtras = staticCompositionLocalOf { light }

val Brand = Color(0xFFFF7A45)
val Danger = Color(0xFFB23A17)

private val lightColors = lightColorScheme(
    primary = Color(0xFF17324D),
    onPrimary = Color.White,
    background = Color.White,
    onBackground = Color(0xFF17212B),
    surface = Color.White,
    onSurface = Color(0xFF17212B),
    onSurfaceVariant = Color(0xFF576573),
    surfaceContainerLow = Color.White,
    surfaceContainerHighest = Color(0xFFDFE4E9),
    outline = Color(0xFF576573),
    outlineVariant = Color(0xFFDFE4E9),
    error = Danger,
)

private val darkColors = darkColorScheme(
    primary = Color(0xFFFF8A57),
    onPrimary = Color(0xFF17212B),
    background = Color(0xFF242C35),
    onBackground = Color(0xFFEDF1F5),
    surface = Color(0xFF242C35),
    onSurface = Color(0xFFEDF1F5),
    onSurfaceVariant = Color(0xFFA6B3C0),
    surfaceContainerLow = Color(0xFF242C35),
    surfaceContainerHighest = Color(0xFF384450),
    outline = Color(0xFFA6B3C0),
    outlineVariant = Color(0xFF384450),
    error = Color(0xFFFF8A7A),
)

@Composable
fun TetherTheme(content: @Composable () -> Unit) {
    val night = isSystemInDarkTheme()
    CompositionLocalProvider(LocalExtras provides if (night) dark else light) {
        MaterialTheme(colorScheme = if (night) darkColors else lightColors, content = content)
    }
}
