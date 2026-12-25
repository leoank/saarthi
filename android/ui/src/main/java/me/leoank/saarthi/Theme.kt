package me.leoank.saarthi

import me.leoank.saarthi.ui.R
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The names today's screens have for their colours, each the role that takes its place
 *  (`becomes` in design/tokens.json, ADR-0102), until the screen is drawn again: a screen of
 *  the design reads [paint] instead. */
object Flame {
    private val now get() = Look.palette

    val Bg get() = now.ground
    val S0 get() = now.surface
    val S1 get() = now.surface
    val S2 get() = now.surface
    val S3 get() = now.rule
    val Line get() = now.rule
    val LineStrong get() = now.ruleStrong

    val Text get() = now.text
    val Soft get() = now.textSoft
    val Dim get() = now.textDim

    /** The old accent. Of the three that take its place, what can be pressed. */
    val Blue get() = now.text
    val Core get() = now.runBright
    val OnBlue get() = now.ground
    val Hot get() = now.attention
    val Ok get() = now.runBright
    val Bad get() = now.bad

    /** The workspaces have no hue any more. */
    val Agents get() = now.textSoft
    val Yajna get() = now.textSoft
    val Machines get() = now.textSoft
    val Nitya get() = now.textSoft

    /** `c` at `alpha` over a card, for tinted fills and borders. */
    fun soft(c: Color, alpha: Float = Tokens.Tint.Fill) = c.copy(alpha = alpha)
}

/** JetBrains Mono, for structure and facts (ADR-0069): machines, paths, branches, counts,
 *  states, rules, the bar, the prompt bar and code. What people and Claude wrote stays in
 *  the phone's sans face. */
val Mono = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
    Font(R.font.jetbrains_mono_semibold, FontWeight.SemiBold),
    Font(R.font.jetbrains_mono_bold, FontWeight.Bold),
)

/** Machine names, paths and branches under a title. */
val MonoMeta = TextStyle(fontFamily = Mono, fontSize = 11.5.sp, lineHeight = 15.sp)

/** Small corners, as a terminal's (ADR-0069); sheets a little rounder. */
private val Corners = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(6.dp),
    medium = RoundedCornerShape(6.dp),
    large = RoundedCornerShape(8.dp),
    extraLarge = RoundedCornerShape(12.dp),
)

/** Material's roles in the theme's, for what still draws with Material. */
private fun scheme(p: Palette) = (if (p.light) lightColorScheme() else darkColorScheme()).copy(
    primary = p.text,
    onPrimary = p.ground,
    primaryContainer = p.surface,
    onPrimaryContainer = p.text,
    inversePrimary = p.run,
    secondary = p.textSoft,
    onSecondary = p.ground,
    secondaryContainer = p.surface,
    onSecondaryContainer = p.text,
    tertiary = p.attention,
    onTertiary = p.ground,
    tertiaryContainer = p.surface,
    onTertiaryContainer = p.attention,
    background = p.ground,
    onBackground = p.text,
    surface = p.ground,
    onSurface = p.text,
    surfaceVariant = p.surface,
    onSurfaceVariant = p.textDim,
    surfaceTint = p.surface,
    inverseSurface = p.text,
    inverseOnSurface = p.ground,
    surfaceBright = p.surface,
    surfaceDim = p.ground,
    surfaceContainerLowest = p.ground,
    surfaceContainerLow = p.surface,
    surfaceContainer = p.surface,
    surfaceContainerHigh = p.surface,
    surfaceContainerHighest = p.rule,
    outline = p.ruleStrong,
    outlineVariant = p.rule,
    scrim = p.ground,
    error = p.bad,
    onError = p.ground,
    errorContainer = p.badWash,
    onErrorContainer = p.bad,
)

/** The app in one of the four themes, with the Hindi or without. */
@Composable
fun SaarthiTheme(palette: Palette = Look.palette, hindi: Boolean = Look.hindi, content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalPalette provides palette, LocalHindi provides hindi) {
        MaterialTheme(colorScheme = remember(palette) { scheme(palette) }, shapes = Corners, content = content)
    }
}
