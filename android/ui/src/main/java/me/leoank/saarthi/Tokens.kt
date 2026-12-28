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

    /** Milliseconds, and how stiff the springs are by which all moves. */
    object Motion {
        const val Knock = 78
        const val Frame = 100
        const val Fast = 120
        const val Base = 200
        const val Slow = 320
        const val Pulse = 900
        /** What a list has more or less, and what steps back from an answer. */
        const val Fade = 2100f
        /** A page, the title between its row and its page's head, a pane's border to where it stands next, and the leaf in the tabs. */
        const val Page = 800f
        /** A pane's border up to a sheet's, and down again. */
        const val Sheet = 950f
        /** A row to its new section, and a sign that shuts before another opens. */
        const val Walk = 530f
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

/** A theme of the design (ADR-0102, docs/design). */
data class Palette(
    val name: String,
    val light: Boolean,
    /** The page. Nearly without colour: at night its OKLCH chroma is 0.005 or less. */
    val ground: Color,
    /** The strip at the head and the foot of a screen, outside the borders. */
    val shade: Color,
    /** What is pressed or chosen, and the line that starts a new session. */
    val surface: Color,
    /** Hairlines. Never text. */
    val rule: Color,
    /** A control's edge, an axis, an unlit step. */
    val ruleStrong: Color,
    /** Titles, values, what a person or Claude wrote. */
    val text: Color,
    /** Second lines, Hindi headlines that carry no state, icons. */
    val textSoft: Color,
    /** Facts at the edge of sight, still read: ages, branches, labels. */
    val textDim: Color,
    /** The diamond in a border's corner tile. */
    val corner: Color,
    /** What needs the person, and nothing else. */
    val attention: Color,
    /** The edge of its leaf. */
    val attentionEdge: Color,
    /** The rule of its pane, and the arch where Claude asks. */
    val attentionRule: Color,
    /** The veins of its leaf. */
    val attentionVein: Color,
    /** The dots of light in the arch. */
    val attentionWash: Color,
    /** Where the person is: the lit leaf, the cursor. Never a message, never text. */
    val place: Color,
    /** The edge of the lit leaf; the microphone while it listens. */
    val placeEdge: Color,
    /** Its veins. */
    val placeVein: Color,
    /** An agent works: its headline and its bars. Chart lines too. */
    val run: Color,
    /** The turning wheel; what was added, what passed. */
    val runBright: Color,
    /** Cache writes, in a bar of tokens. */
    val runMid: Color,
    /** Cache reads; the dots under a chart; the dial's unused rim. */
    val runDot: Color,
    /** Behind an added line. */
    val runWash: Color,
    /** What failed, what was removed, a disk that is full, ending a session. */
    val bad: Color,
    /** The dots under its chart. */
    val badDot: Color,
    /** Behind a removed line. */
    val badWash: Color,
    /** The walls of the monastery's plan, on an empty screen. */
    val plan: Color,
    /** The dots in its cells. */
    val planDot: Color,
    /** In code: the language's own words, and in a command its programs, which are strong. */
    val codeWord: Color,
    /** In code: what is in quotes. */
    val codeText: Color,
    /** In code: numbers, options, variables. */
    val codeValue: Color,
    /** The seven leaves of a border, in their order. */
    val leaves: List<Color>,
    /** The seals' stones by name. */
    val stones: Map<String, Stone>,
)

/** What a machine's seal is drawn in. */
class Stone(val ground: Color, val shade: Color, val figure: Color, val edge: Color)

object Palettes {
    private val night = mapOf(
        "ash" to Stone(Color(0xFF1A1C1C), Color(0xFF3C4141), Color(0xFF6E7677), Color(0xFFB5BCBC)),
        "clay" to Stone(Color(0xFF201A18), Color(0xFF4C3B35), Color(0xFF8A6D62), Color(0xFFCEB4AA)),
        "lilac" to Stone(Color(0xFF1C1B20), Color(0xFF423D4C), Color(0xFF786F89), Color(0xFFBDB6CD)),
        "moss" to Stone(Color(0xFF1A1D18), Color(0xFF3A4335), Color(0xFF6A7A62), Color(0xFFB2C0AB)),
        "plum" to Stone(Color(0xFF1F1A1D), Color(0xFF4A3A43), Color(0xFF876B7A), Color(0xFFCBB3BF)),
        "sand" to Stone(Color(0xFF1E1C17), Color(0xFF453F30), Color(0xFF7E7359), Color(0xFFC3BAA3)),
        "sea" to Stone(Color(0xFF171D1D), Color(0xFF304443), Color(0xFF587D7A), Color(0xFFA4C2BF)),
        "slate" to Stone(Color(0xFF181C20), Color(0xFF34414D), Color(0xFF61778B), Color(0xFFAABDCF)),
    )
    private val day = mapOf(
        "ash" to Stone(Color(0xFFE3E7E7), Color(0xFF899595), Color(0xFFA8B4B4), Color(0xFF404A4A)),
        "clay" to Stone(Color(0xFFF1E3DD), Color(0xFFB08878), Color(0xFFD0A696), Color(0xFF5F3F32)),
        "lilac" to Stone(Color(0xFFE8E4F1), Color(0xFF978BAF), Color(0xFFB6AAD0), Color(0xFF4C425F)),
        "moss" to Stone(Color(0xFFE1E9DD), Color(0xFF849A78), Color(0xFFA2B996), Color(0xFF3C4E32)),
        "plum" to Stone(Color(0xFFF0E2E9), Color(0xFFAC859A), Color(0xFFCCA4B9), Color(0xFF5B3D4E)),
        "sand" to Stone(Color(0xFFEBE6D9), Color(0xFFA0916C), Color(0xFFC0B089), Color(0xFF534627)),
        "sea" to Stone(Color(0xFFD9EAE9), Color(0xFF6A9D9A), Color(0xFF89BDB9), Color(0xFF23504E)),
        "slate" to Stone(Color(0xFFDDE8F2), Color(0xFF7696B2), Color(0xFF94B5D2), Color(0xFF304B61)),
    )
    val Dusk = Palette(
        name = "dusk",
        light = false,
        ground = Color(0xFF121010),
        shade = Color(0xFF111D1D),
        surface = Color(0xFF1E1B1A),
        rule = Color(0xFF363331),
        ruleStrong = Color(0xFF575352),
        text = Color(0xFFE9E2D2),
        textSoft = Color(0xFFB3AEA3),
        textDim = Color(0xFF808986),
        corner = Color(0xFF6E4246),
        attention = Color(0xFFD7B586),
        attentionEdge = Color(0xFFE5D5B6),
        attentionRule = Color(0xFF947453),
        attentionVein = Color(0xFF644C38),
        attentionWash = Color(0xFF2E241B),
        place = Color(0xFFBB474B),
        placeEdge = Color(0xFFCE8A83),
        placeVein = Color(0xFF401F21),
        run = Color(0xFF6DA598),
        runBright = Color(0xFF8BBEAE),
        runMid = Color(0xFF3C5C59),
        runDot = Color(0xFF273B3A),
        runWash = Color(0xFF182523),
        bad = Color(0xFFD592AF),
        badDot = Color(0xFF6C3D51),
        badWash = Color(0xFF2E1E25),
        plan = Color(0xFF1B2929),
        planDot = Color(0xFF324242),
        codeWord = Color(0xFFB7B0DC),
        codeText = Color(0xFF95BBD4),
        codeValue = Color(0xFFB6B98F),
        leaves = listOf(Color(0xFF1F2928), Color(0xFF45272A), Color(0xFF1F2928), Color(0xFF1E272E), Color(0xFF1F2928), Color(0xFF242B26), Color(0xFF1E272E)),
        stones = night,
    )
    val Soot = Palette(
        name = "soot",
        light = false,
        ground = Color(0xFF11100E),
        shade = Color(0xFF101D1C),
        surface = Color(0xFF1D1B18),
        rule = Color(0xFF353330),
        ruleStrong = Color(0xFF565450),
        text = Color(0xFFE8E1D2),
        textSoft = Color(0xFFB3AEA3),
        textDim = Color(0xFF7F8985),
        corner = Color(0xFF565450),
        attention = Color(0xFFD7B585),
        attentionEdge = Color(0xFFE5D5B6),
        attentionRule = Color(0xFF947453),
        attentionVein = Color(0xFF644C38),
        attentionWash = Color(0xFF2E241B),
        place = Color(0xFFBB474B),
        placeEdge = Color(0xFFCE8A83),
        placeVein = Color(0xFF3F1F21),
        run = Color(0xFF6DA598),
        runBright = Color(0xFF8BBEAE),
        runMid = Color(0xFF3C5C59),
        runDot = Color(0xFF263A39),
        runWash = Color(0xFF182523),
        bad = Color(0xFFD592AF),
        badDot = Color(0xFF6C3D51),
        badWash = Color(0xFF2D1E25),
        plan = Color(0xFF1B2828),
        planDot = Color(0xFF324141),
        codeWord = Color(0xFFB7B0DC),
        codeText = Color(0xFF95BBD4),
        codeValue = Color(0xFFB5B98E),
        leaves = listOf(Color(0xFF1F2828), Color(0xFF1D272E), Color(0xFF1F2828), Color(0xFF242C26), Color(0xFF1F2828), Color(0xFF242C26), Color(0xFF1D272E)),
        stones = night,
    )
    val Lac = Palette(
        name = "lac",
        light = false,
        ground = Color(0xFF131010),
        shade = Color(0xFF241819),
        surface = Color(0xFF1E1B1A),
        rule = Color(0xFF373232),
        ruleStrong = Color(0xFF585353),
        text = Color(0xFFE9E2D2),
        textSoft = Color(0xFFB4AEA4),
        textDim = Color(0xFF8D8683),
        corner = Color(0xFF585353),
        attention = Color(0xFFD7B586),
        attentionEdge = Color(0xFFE5D6B6),
        attentionRule = Color(0xFF947453),
        attentionVein = Color(0xFF654D38),
        attentionWash = Color(0xFF2F251C),
        place = Color(0xFFBB474B),
        placeEdge = Color(0xFFCE8A83),
        placeVein = Color(0xFF401F21),
        run = Color(0xFF6DA598),
        runBright = Color(0xFF8BBEAE),
        runMid = Color(0xFF3C5C59),
        runDot = Color(0xFF273C3A),
        runWash = Color(0xFF182524),
        bad = Color(0xFFD592AF),
        badDot = Color(0xFF6C3D51),
        badWash = Color(0xFF2E1E25),
        plan = Color(0xFF302426),
        planDot = Color(0xFF4B3C3E),
        codeWord = Color(0xFFB7B0DC),
        codeText = Color(0xFF95BBD4),
        codeValue = Color(0xFFB6B98F),
        leaves = listOf(Color(0xFF302525), Color(0xFF2C2327), Color(0xFF302525), Color(0xFF222A2A), Color(0xFF302525), Color(0xFF2C2327), Color(0xFF302525)),
        stones = night,
    )
    val Day = Palette(
        name = "day",
        light = true,
        ground = Color(0xFFF1E9DB),
        shade = Color(0xFFDEE4D7),
        surface = Color(0xFFF8F2E7),
        rule = Color(0xFFB8CAC1),
        ruleStrong = Color(0xFF7D9A93),
        text = Color(0xFF0B1F21),
        textSoft = Color(0xFF314446),
        textDim = Color(0xFF506161),
        corner = Color(0xFF7D9A93),
        attention = Color(0xFF904518),
        attentionEdge = Color(0xFF6E351A),
        attentionRule = Color(0xFFC57E44),
        attentionVein = Color(0xFFE7A968),
        attentionWash = Color(0xFFFFC56C),
        place = Color(0xFFC52D1F),
        placeEdge = Color(0xFF831B16),
        placeVein = Color(0xFFF8CCCB),
        run = Color(0xFF1C6F65),
        runBright = Color(0xFF10635A),
        runMid = Color(0xFF5C9D91),
        runDot = Color(0xFFA4CCC2),
        runWash = Color(0xFFCEE2DC),
        bad = Color(0xFF8F286B),
        badDot = Color(0xFFD27FA0),
        badWash = Color(0xFFF0D7DF),
        plan = Color(0xFFBCD9CE),
        planDot = Color(0xFFA0C2B5),
        codeWord = Color(0xFF4F4478),
        codeText = Color(0xFF1C506F),
        codeValue = Color(0xFF4C4E15),
        leaves = listOf(Color(0xFFCADED2), Color(0xFFC6DBE4), Color(0xFFCADED2), Color(0xFFCADAC7), Color(0xFFCADED2), Color(0xFFCADAC7), Color(0xFFC6DBE4)),
        stones = day,
    )

    /** The default first. */
    val All = listOf(Dusk, Soot, Lac, Day)
}

/** The distances that may stand between two lines, rules or edges, and the phone's vertical lines from the left edge. */
object Step {
    val X4 = 4.dp
    val X8 = 8.dp
    val X12 = 12.dp
    val X16 = 16.dp
    val X20 = 20.dp
    val X24 = 24.dp
    val X28 = 28.dp
    val X32 = 32.dp
    val X40 = 40.dp
    val X44 = 44.dp
    val X48 = 48.dp
    val X56 = 56.dp
    val X60 = 60.dp
    val X64 = 64.dp
    val X72 = 72.dp
    val X80 = 80.dp
    val Margin = 20.dp
    val Sign = 28.dp
    val Text = 48.dp
}

/** The design's type but for its faces, IBM Plex Mono and, for the Hindi, Anek Devanagari, which the app has yet to carry. */
object Style {
    val Text = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.W400, lineHeight = 1.4286.em)
    val Strong = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.W600, lineHeight = 1.4286.em)
    val Title = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.W600, lineHeight = 1.4118.em)
    val Figure = TextStyle(fontSize = 30.sp, fontWeight = FontWeight.W600, lineHeight = 1.3333.em)
    val HindiHeadline = TextStyle(fontSize = 31.35.sp, fontWeight = FontWeight.W600, lineHeight = 1.2759.em)
    val HindiLine = TextStyle(fontSize = 18.8.sp, fontWeight = FontWeight.W600, lineHeight = 1.0638.em)
}
