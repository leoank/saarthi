// Written by `cargo xtask tokens` from design/tokens.json; edit that.
package me.leoank.saarthi

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

/** The design tokens (ADR-0097). */
object Tokens {
    /** The page. */
    val Bg = Color(0xFF090B10)
    /** Recessed: inputs, the bar, a tool's output. */
    val Surface0 = Color(0xFF0D1016)
    /** Cards and sheets. */
    val Surface1 = Color(0xFF131922)
    /** Raised: chips, prompts, the prompt bar. */
    val Surface2 = Color(0xFF1A222E)
    /** The highest: a meter's track. */
    val Surface3 = Color(0xFF202935)
    /** Hairlines between surfaces. */
    val Line = Color(0xFF222B38)
    /** A control's border; never text. */
    val LineStrong = Color(0xFF323C4C)
    val Text = Color(0xFFEAEEF5)
    /** Secondary text. */
    val TextSoft = Color(0xFFBCC5D1)
    /** Facts at the edge of sight, still read. */
    val TextDim = Color(0xFF8B95A4)
    /** The flame's blue. */
    val Accent = Color(0xFF5388D7)
    /** Its pale core: highlights and the hot end of gradients. */
    val AccentCore = Color(0xFF91C8E5)
    /** Text on the accent. */
    val OnAccent = Color(0xFF04101F)
    /** What needs the owner, and nothing else. */
    val Attention = Color(0xFFE6AC58)
    /** Ready and healthy. */
    val Ok = Color(0xFF68BC9B)
    /** Failed, and what destroys. */
    val Bad = Color(0xFFDF7676)
    /** Code and diffs. */
    val CodeBg = Color(0xFF1A222E)
    /** What is chosen. */
    val Selection = Color(0xFF1A2A42)
    /** The Agents workspace. */
    val Agents = Color(0xFF6999DC)
    /** The yajna workspace. */
    val Yajna = Color(0xFFD09C68)
    /** The Machines workspace. */
    val Machines = Color(0xFF61C099)
    /** The Nitya workspace. */
    val Nitya = Color(0xFFAF9BE8)

    /** The accent on a light surface. */
    val LightAccent = Color(0xFF2F5FA8)

    /** How much of a colour a tint has. */
    object Tint {
        const val Wash = 0.08f
        const val Fill = 0.14f
        const val Edge = 0.45f
    }

    object Type {
        val Title = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.W600, lineHeight = 1.5.em)
        val Body = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.W400, lineHeight = 1.5.em)
        val BodyS = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.W400, lineHeight = 1.43.em)
        val Caption = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.W400, lineHeight = 1.33.em)
        val MonoTitle = TextStyle(fontFamily = Mono, fontSize = 15.sp, fontWeight = FontWeight.W500, lineHeight = 1.33.em)
        val MonoBody = TextStyle(fontFamily = Mono, fontSize = 13.sp, fontWeight = FontWeight.W400, lineHeight = 1.4.em)
        val MonoMeta = TextStyle(fontFamily = Mono, fontSize = 11.5.sp, fontWeight = FontWeight.W400, lineHeight = 1.3.em)
        val MonoLabel = TextStyle(fontFamily = Mono, fontSize = 11.sp, fontWeight = FontWeight.W500, lineHeight = 1.36.em)
    }

    object Space {
        val X2 = 2.dp
        val X4 = 4.dp
        val X6 = 6.dp
        val X8 = 8.dp
        val X12 = 12.dp
        val X16 = 16.dp
        val X24 = 24.dp
        val X32 = 32.dp
    }

    object Radius {
        val Tag = 4.dp
        val Control = 6.dp
        val Sheet = 12.dp
    }

    /** Milliseconds, and the springs as damping and stiffness. */
    object Motion {
        const val Frame = 100
        const val Fast = 120
        const val Base = 200
        const val Slow = 320
        const val Pulse = 900
        const val SpatialDamping = 0.9f
        const val SpatialStiffness = 700f
        const val EffectsDamping = 1.0f
        const val EffectsStiffness = 1600f
    }

    object Glyph {
        const val Agents = "◆"
        const val Done = "✓"
        const val Failed = "✗"
        const val Gutter = "▌"
        const val Machines = "❯_"
        const val Mark = "◆"
        const val Nitya = "✦"
        const val Off = "○"
        const val On = "●"
        const val Prompt = "❯"
        const val Rule = "─"
        const val Stopped = "■"
        const val Yajna = "▤"
        const val Spinner = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"
    }
}
