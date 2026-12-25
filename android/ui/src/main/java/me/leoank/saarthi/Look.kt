package me.leoank.saarthi

import android.content.SharedPreferences
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import me.leoank.saarthi.ui.R

/** How the app looks on this phone (ADR-0102): one of the four themes, and whether the Hindi
 *  stands beside the English. Chosen in Settings and kept across launches. Screens read it
 *  through [paint] and [LocalHindi]; only the old names in [Flame] read it from here. */
object Look {
    var palette by mutableStateOf(Palettes.Dusk)
        private set
    var hindi by mutableStateOf(true)
        private set

    fun load(prefs: SharedPreferences) {
        val name = prefs.getString("theme", null)
        palette = Palettes.All.firstOrNull { it.name == name } ?: Palettes.Dusk
        hindi = prefs.getBoolean("hindi", true)
    }

    fun choose(prefs: SharedPreferences, to: Palette) {
        palette = to
        prefs.edit().putString("theme", to.name).apply()
    }

    fun showHindi(prefs: SharedPreferences, on: Boolean) {
        hindi = on
        prefs.edit().putBoolean("hindi", on).apply()
    }
}

val LocalPalette = staticCompositionLocalOf { Palettes.Dusk }
val LocalHindi = staticCompositionLocalOf { true }

/** The theme's colours by what each is for (docs/design, *Colour*). */
val paint: Palette
    @Composable @ReadOnlyComposable get() = LocalPalette.current

/** IBM Plex Mono, the one face for reading. */
val Plex = FontFamily(
    Font(R.font.ibm_plex_mono_regular, FontWeight.Normal),
    Font(R.font.ibm_plex_mono_semibold, FontWeight.SemiBold),
)

/** The design's type (docs/design, *Type*): one size on a screen, and a page's own title. */
object Type {
    val Text = face(Style.Text)
    val Strong = face(Style.Strong)
    val Title = face(Style.Title)

    // A line's box is as high as its line, with the letters in its middle, so that a baseline
    // lies where the grid has it.
    private fun face(s: TextStyle) = s.copy(
        fontFamily = Plex,
        platformStyle = PlatformTextStyle(includeFontPadding = false),
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )
}
