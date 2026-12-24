package me.leoank.saarthi

import me.leoank.saarthi.ui.R
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The blue-flame palette (ADR-0068), muted (ADR-0076): near-black tinted blue, surfaces a few percent apart
 *  and set off by hairlines, a gas-flame blue with its pale core, and the flame's hot amber
 *  kept for what needs the owner. Dark only. The app's names for the design tokens
 *  (`design/tokens.json`, ADR-0097); Material's roles are the scheme below. */
object Flame {
    val Bg = Tokens.Bg
    /** Recessed: code, inputs, the bar. */
    val S0 = Tokens.Surface0
    /** Cards and sheets. */
    val S1 = Tokens.Surface1
    /** Raised: chips, prompts, the prompt bar. */
    val S2 = Tokens.Surface2
    val S3 = Tokens.Surface3
    /** Hairlines between surfaces. */
    val Line = Tokens.Line
    val LineStrong = Tokens.LineStrong

    val Text = Tokens.Text
    val Soft = Tokens.TextSoft
    val Dim = Tokens.TextDim

    /** The flame's blue, the accent. */
    val Blue = Tokens.Accent
    /** Its pale core: highlights and the hot end of gradients. */
    val Core = Tokens.AccentCore
    val OnBlue = Tokens.OnAccent
    /** What needs the owner, and nothing else. */
    val Hot = Tokens.Attention
    val Ok = Tokens.Ok
    val Bad = Tokens.Bad

    /** A hue per workspace, for its tab, icons and highlights. */
    val Agents = Tokens.Agents
    val Yajna = Tokens.Yajna
    val Machines = Tokens.Machines
    val Nitya = Tokens.Nitya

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

private val Scheme = darkColorScheme(
    primary = Flame.Blue,
    onPrimary = Flame.OnBlue,
    primaryContainer = Tokens.Selection,
    onPrimaryContainer = Color(0xFFD3E2F7),
    inversePrimary = Tokens.LightAccent,
    secondary = Flame.Core,
    onSecondary = Flame.OnBlue,
    secondaryContainer = Flame.S2,
    onSecondaryContainer = Flame.Text,
    tertiary = Flame.Hot,
    onTertiary = Color(0xFF231500),
    tertiaryContainer = Color(0xFF322E29),
    onTertiaryContainer = Color(0xFFFFDDA8),
    background = Flame.Bg,
    onBackground = Flame.Text,
    surface = Flame.Bg,
    onSurface = Flame.Text,
    surfaceVariant = Flame.S1,
    onSurfaceVariant = Flame.Dim,
    surfaceTint = Flame.Blue,
    inverseSurface = Flame.Text,
    inverseOnSurface = Flame.Bg,
    surfaceBright = Flame.S3,
    surfaceDim = Flame.Bg,
    surfaceContainerLowest = Color(0xFF07090C),
    surfaceContainerLow = Flame.S0,
    surfaceContainer = Flame.S1,
    surfaceContainerHigh = Flame.S2,
    surfaceContainerHighest = Flame.S3,
    outline = Flame.LineStrong,
    outlineVariant = Flame.Line,
    scrim = Color(0xFF000000),
    error = Flame.Bad,
    onError = Color(0xFF2A0505),
    errorContainer = Color(0xFF3A1518),
    onErrorContainer = Color(0xFFFFD6D6),
)

@Composable
fun SaarthiTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = Scheme, shapes = Corners, content = content)
}
