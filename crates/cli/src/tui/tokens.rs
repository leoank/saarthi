//! Written by `cargo xtask tokens` from design/tokens.json; edit that.
//! The design tokens a terminal can take (ADR-0097).
#![allow(dead_code)]

use ratatui::style::Color;

/// A colour, and what stands for it on a terminal of 16.
pub struct Role {
    pub rgb: Color,
    pub ansi: Color,
}

/// The page.
pub const BG: Role = Role { rgb: Color::Rgb(0x09, 0x0b, 0x10), ansi: Color::Reset };
/// Recessed: inputs, the bar, a tool's output.
pub const SURFACE_0: Role = Role { rgb: Color::Rgb(0x0d, 0x10, 0x16), ansi: Color::Reset };
/// Cards and sheets.
pub const SURFACE_1: Role = Role { rgb: Color::Rgb(0x13, 0x19, 0x22), ansi: Color::Reset };
/// Raised: chips, prompts, the prompt bar.
pub const SURFACE_2: Role = Role { rgb: Color::Rgb(0x1a, 0x22, 0x2e), ansi: Color::DarkGray };
/// The highest: a meter's track.
pub const SURFACE_3: Role = Role { rgb: Color::Rgb(0x20, 0x29, 0x35), ansi: Color::DarkGray };
/// Hairlines between surfaces.
pub const LINE: Role = Role { rgb: Color::Rgb(0x22, 0x2b, 0x38), ansi: Color::DarkGray };
/// A control's border; never text.
pub const LINE_STRONG: Role = Role { rgb: Color::Rgb(0x32, 0x3c, 0x4c), ansi: Color::DarkGray };
pub const TEXT: Role = Role { rgb: Color::Rgb(0xea, 0xee, 0xf5), ansi: Color::Reset };
/// Secondary text.
pub const TEXT_SOFT: Role = Role { rgb: Color::Rgb(0xbc, 0xc5, 0xd1), ansi: Color::Gray };
/// Facts at the edge of sight, still read.
pub const TEXT_DIM: Role = Role { rgb: Color::Rgb(0x8b, 0x95, 0xa4), ansi: Color::DarkGray };
/// The flame's blue.
pub const ACCENT: Role = Role { rgb: Color::Rgb(0x53, 0x88, 0xd7), ansi: Color::Blue };
/// Its pale core: highlights and the hot end of gradients.
pub const ACCENT_CORE: Role = Role { rgb: Color::Rgb(0x91, 0xc8, 0xe5), ansi: Color::Cyan };
/// Text on the accent.
pub const ON_ACCENT: Role = Role { rgb: Color::Rgb(0x04, 0x10, 0x1f), ansi: Color::Black };
/// What needs the owner, and nothing else.
pub const ATTENTION: Role = Role { rgb: Color::Rgb(0xe6, 0xac, 0x58), ansi: Color::Yellow };
/// Ready and healthy.
pub const OK: Role = Role { rgb: Color::Rgb(0x68, 0xbc, 0x9b), ansi: Color::Green };
/// Failed, and what destroys.
pub const BAD: Role = Role { rgb: Color::Rgb(0xdf, 0x76, 0x76), ansi: Color::Red };
/// Code and diffs.
pub const CODE_BG: Role = Role { rgb: Color::Rgb(0x1a, 0x22, 0x2e), ansi: Color::Reset };
/// What is chosen.
pub const SELECTION: Role = Role { rgb: Color::Rgb(0x1a, 0x2a, 0x42), ansi: Color::DarkGray };
/// The Agents workspace.
pub const AGENTS: Role = Role { rgb: Color::Rgb(0x69, 0x99, 0xdc), ansi: Color::Blue };
/// The yajna workspace.
pub const YAJNA: Role = Role { rgb: Color::Rgb(0xd0, 0x9c, 0x68), ansi: Color::Yellow };
/// The Machines workspace.
pub const MACHINES: Role = Role { rgb: Color::Rgb(0x61, 0xc0, 0x99), ansi: Color::Green };
/// The Nitya workspace.
pub const NITYA: Role = Role { rgb: Color::Rgb(0xaf, 0x9b, 0xe8), ansi: Color::Magenta };

pub const GLYPH_AGENTS: &str = "◆";
pub const GLYPH_DONE: &str = "✓";
pub const GLYPH_FAILED: &str = "✗";
pub const GLYPH_GUTTER: &str = "▌";
pub const GLYPH_MACHINES: &str = "❯_";
pub const GLYPH_MARK: &str = "◆";
pub const GLYPH_NITYA: &str = "✦";
pub const GLYPH_OFF: &str = "○";
pub const GLYPH_ON: &str = "●";
pub const GLYPH_PROMPT: &str = "❯";
pub const GLYPH_RULE: &str = "─";
pub const GLYPH_STOPPED: &str = "■";
pub const GLYPH_YAJNA: &str = "▤";
pub const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

/// A theme of the design (ADR-0102, docs/design).
pub struct Theme {
    pub name: &'static str,
    pub light: bool,
    /// The page. Nearly without colour: at night its OKLCH chroma is 0.005 or less.
    pub ground: Role,
    /// The strip at the head and the foot of a screen, outside the borders.
    pub shade: Role,
    /// What is pressed or chosen, and the line that starts a new session.
    pub surface: Role,
    /// Hairlines. Never text.
    pub rule: Role,
    /// A control's edge, an axis, an unlit step.
    pub rule_strong: Role,
    /// Titles, values, what a person or Claude wrote.
    pub text: Role,
    /// Second lines, Hindi headlines that carry no state, icons.
    pub text_soft: Role,
    /// Facts at the edge of sight, still read: ages, branches, labels.
    pub text_dim: Role,
    /// The diamond in a border's corner tile.
    pub corner: Role,
    /// What needs the person, and nothing else.
    pub attention: Role,
    /// The edge of its leaf.
    pub attention_edge: Role,
    /// The rule of its pane, and the arch where Claude asks.
    pub attention_rule: Role,
    /// The veins of its leaf.
    pub attention_vein: Role,
    /// The dots of light in the arch.
    pub attention_wash: Role,
    /// Where the person is: the lit leaf, the cursor. Never a message, never text.
    pub place: Role,
    /// The edge of the lit leaf; the microphone while it listens.
    pub place_edge: Role,
    /// Its veins.
    pub place_vein: Role,
    /// An agent works: its headline and its bars. Chart lines too.
    pub run: Role,
    /// The turning wheel; what was added, what passed.
    pub run_bright: Role,
    /// Cache writes, in a bar of tokens.
    pub run_mid: Role,
    /// Cache reads; the dots under a chart; the dial's unused rim.
    pub run_dot: Role,
    /// Behind an added line.
    pub run_wash: Role,
    /// What failed, what was removed, a disk that is full, ending a session.
    pub bad: Role,
    /// The dots under its chart.
    pub bad_dot: Role,
    /// Behind a removed line.
    pub bad_wash: Role,
    /// The walls of the monastery's plan, on an empty screen.
    pub plan: Role,
    /// The dots in its cells.
    pub plan_dot: Role,
    /// In code: the language's own words, and in a command its programs, which are strong.
    pub code_word: Role,
    /// In code: what is in quotes.
    pub code_text: Role,
    /// In code: numbers, options, variables.
    pub code_value: Role,
    /// The seven leaves of a border, in their order.
    pub leaves: [Role; 7],
}

pub const DUSK: Theme = Theme {
    name: "dusk",
    light: false,
    ground: Role { rgb: Color::Rgb(0x12, 0x10, 0x10), ansi: Color::Reset },
    shade: Role { rgb: Color::Rgb(0x11, 0x1d, 0x1d), ansi: Color::Reset },
    surface: Role { rgb: Color::Rgb(0x1e, 0x1b, 0x1a), ansi: Color::DarkGray },
    rule: Role { rgb: Color::Rgb(0x36, 0x33, 0x31), ansi: Color::DarkGray },
    rule_strong: Role { rgb: Color::Rgb(0x57, 0x53, 0x52), ansi: Color::DarkGray },
    text: Role { rgb: Color::Rgb(0xe9, 0xe2, 0xd2), ansi: Color::Reset },
    text_soft: Role { rgb: Color::Rgb(0xb3, 0xae, 0xa3), ansi: Color::Gray },
    text_dim: Role { rgb: Color::Rgb(0x80, 0x89, 0x86), ansi: Color::DarkGray },
    corner: Role { rgb: Color::Rgb(0x6e, 0x42, 0x46), ansi: Color::DarkGray },
    attention: Role { rgb: Color::Rgb(0xd7, 0xb5, 0x86), ansi: Color::Yellow },
    attention_edge: Role { rgb: Color::Rgb(0xe5, 0xd5, 0xb6), ansi: Color::Yellow },
    attention_rule: Role { rgb: Color::Rgb(0x94, 0x74, 0x53), ansi: Color::Yellow },
    attention_vein: Role { rgb: Color::Rgb(0x64, 0x4c, 0x38), ansi: Color::Yellow },
    attention_wash: Role { rgb: Color::Rgb(0x2e, 0x24, 0x1b), ansi: Color::DarkGray },
    place: Role { rgb: Color::Rgb(0xbb, 0x47, 0x4b), ansi: Color::Red },
    place_edge: Role { rgb: Color::Rgb(0xce, 0x8a, 0x83), ansi: Color::Red },
    place_vein: Role { rgb: Color::Rgb(0x40, 0x1f, 0x21), ansi: Color::Reset },
    run: Role { rgb: Color::Rgb(0x6d, 0xa5, 0x98), ansi: Color::Cyan },
    run_bright: Role { rgb: Color::Rgb(0x8b, 0xbe, 0xae), ansi: Color::Cyan },
    run_mid: Role { rgb: Color::Rgb(0x3c, 0x5c, 0x59), ansi: Color::Cyan },
    run_dot: Role { rgb: Color::Rgb(0x27, 0x3b, 0x3a), ansi: Color::DarkGray },
    run_wash: Role { rgb: Color::Rgb(0x18, 0x25, 0x23), ansi: Color::Reset },
    bad: Role { rgb: Color::Rgb(0xd5, 0x92, 0xaf), ansi: Color::Magenta },
    bad_dot: Role { rgb: Color::Rgb(0x6c, 0x3d, 0x51), ansi: Color::Magenta },
    bad_wash: Role { rgb: Color::Rgb(0x2e, 0x1e, 0x25), ansi: Color::Reset },
    plan: Role { rgb: Color::Rgb(0x1b, 0x29, 0x29), ansi: Color::DarkGray },
    plan_dot: Role { rgb: Color::Rgb(0x32, 0x42, 0x42), ansi: Color::DarkGray },
    code_word: Role { rgb: Color::Rgb(0xb7, 0xb0, 0xdc), ansi: Color::Reset },
    code_text: Role { rgb: Color::Rgb(0x95, 0xbb, 0xd4), ansi: Color::Reset },
    code_value: Role { rgb: Color::Rgb(0xb6, 0xb9, 0x8f), ansi: Color::Reset },
    leaves: [
        Role { rgb: Color::Rgb(0x1f, 0x29, 0x28), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x45, 0x27, 0x2a), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1f, 0x29, 0x28), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1e, 0x27, 0x2e), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1f, 0x29, 0x28), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x24, 0x2b, 0x26), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1e, 0x27, 0x2e), ansi: Color::DarkGray },
    ],
};
pub const SOOT: Theme = Theme {
    name: "soot",
    light: false,
    ground: Role { rgb: Color::Rgb(0x11, 0x10, 0x0e), ansi: Color::Reset },
    shade: Role { rgb: Color::Rgb(0x10, 0x1d, 0x1c), ansi: Color::Reset },
    surface: Role { rgb: Color::Rgb(0x1d, 0x1b, 0x18), ansi: Color::DarkGray },
    rule: Role { rgb: Color::Rgb(0x35, 0x33, 0x30), ansi: Color::DarkGray },
    rule_strong: Role { rgb: Color::Rgb(0x56, 0x54, 0x50), ansi: Color::DarkGray },
    text: Role { rgb: Color::Rgb(0xe8, 0xe1, 0xd2), ansi: Color::Reset },
    text_soft: Role { rgb: Color::Rgb(0xb3, 0xae, 0xa3), ansi: Color::Gray },
    text_dim: Role { rgb: Color::Rgb(0x7f, 0x89, 0x85), ansi: Color::DarkGray },
    corner: Role { rgb: Color::Rgb(0x56, 0x54, 0x50), ansi: Color::DarkGray },
    attention: Role { rgb: Color::Rgb(0xd7, 0xb5, 0x85), ansi: Color::Yellow },
    attention_edge: Role { rgb: Color::Rgb(0xe5, 0xd5, 0xb6), ansi: Color::Yellow },
    attention_rule: Role { rgb: Color::Rgb(0x94, 0x74, 0x53), ansi: Color::Yellow },
    attention_vein: Role { rgb: Color::Rgb(0x64, 0x4c, 0x38), ansi: Color::Yellow },
    attention_wash: Role { rgb: Color::Rgb(0x2e, 0x24, 0x1b), ansi: Color::DarkGray },
    place: Role { rgb: Color::Rgb(0xbb, 0x47, 0x4b), ansi: Color::Red },
    place_edge: Role { rgb: Color::Rgb(0xce, 0x8a, 0x83), ansi: Color::Red },
    place_vein: Role { rgb: Color::Rgb(0x3f, 0x1f, 0x21), ansi: Color::Reset },
    run: Role { rgb: Color::Rgb(0x6d, 0xa5, 0x98), ansi: Color::Cyan },
    run_bright: Role { rgb: Color::Rgb(0x8b, 0xbe, 0xae), ansi: Color::Cyan },
    run_mid: Role { rgb: Color::Rgb(0x3c, 0x5c, 0x59), ansi: Color::Cyan },
    run_dot: Role { rgb: Color::Rgb(0x26, 0x3a, 0x39), ansi: Color::DarkGray },
    run_wash: Role { rgb: Color::Rgb(0x18, 0x25, 0x23), ansi: Color::Reset },
    bad: Role { rgb: Color::Rgb(0xd5, 0x92, 0xaf), ansi: Color::Magenta },
    bad_dot: Role { rgb: Color::Rgb(0x6c, 0x3d, 0x51), ansi: Color::Magenta },
    bad_wash: Role { rgb: Color::Rgb(0x2d, 0x1e, 0x25), ansi: Color::Reset },
    plan: Role { rgb: Color::Rgb(0x1b, 0x28, 0x28), ansi: Color::DarkGray },
    plan_dot: Role { rgb: Color::Rgb(0x32, 0x41, 0x41), ansi: Color::DarkGray },
    code_word: Role { rgb: Color::Rgb(0xb7, 0xb0, 0xdc), ansi: Color::Reset },
    code_text: Role { rgb: Color::Rgb(0x95, 0xbb, 0xd4), ansi: Color::Reset },
    code_value: Role { rgb: Color::Rgb(0xb5, 0xb9, 0x8e), ansi: Color::Reset },
    leaves: [
        Role { rgb: Color::Rgb(0x1f, 0x28, 0x28), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1d, 0x27, 0x2e), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1f, 0x28, 0x28), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x24, 0x2c, 0x26), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1f, 0x28, 0x28), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x24, 0x2c, 0x26), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x1d, 0x27, 0x2e), ansi: Color::DarkGray },
    ],
};
pub const LAC: Theme = Theme {
    name: "lac",
    light: false,
    ground: Role { rgb: Color::Rgb(0x13, 0x10, 0x10), ansi: Color::Reset },
    shade: Role { rgb: Color::Rgb(0x24, 0x18, 0x19), ansi: Color::Reset },
    surface: Role { rgb: Color::Rgb(0x1e, 0x1b, 0x1a), ansi: Color::DarkGray },
    rule: Role { rgb: Color::Rgb(0x37, 0x32, 0x32), ansi: Color::DarkGray },
    rule_strong: Role { rgb: Color::Rgb(0x58, 0x53, 0x53), ansi: Color::DarkGray },
    text: Role { rgb: Color::Rgb(0xe9, 0xe2, 0xd2), ansi: Color::Reset },
    text_soft: Role { rgb: Color::Rgb(0xb4, 0xae, 0xa4), ansi: Color::Gray },
    text_dim: Role { rgb: Color::Rgb(0x8d, 0x86, 0x83), ansi: Color::DarkGray },
    corner: Role { rgb: Color::Rgb(0x58, 0x53, 0x53), ansi: Color::DarkGray },
    attention: Role { rgb: Color::Rgb(0xd7, 0xb5, 0x86), ansi: Color::Yellow },
    attention_edge: Role { rgb: Color::Rgb(0xe5, 0xd6, 0xb6), ansi: Color::Yellow },
    attention_rule: Role { rgb: Color::Rgb(0x94, 0x74, 0x53), ansi: Color::Yellow },
    attention_vein: Role { rgb: Color::Rgb(0x65, 0x4d, 0x38), ansi: Color::Yellow },
    attention_wash: Role { rgb: Color::Rgb(0x2f, 0x25, 0x1c), ansi: Color::DarkGray },
    place: Role { rgb: Color::Rgb(0xbb, 0x47, 0x4b), ansi: Color::Red },
    place_edge: Role { rgb: Color::Rgb(0xce, 0x8a, 0x83), ansi: Color::Red },
    place_vein: Role { rgb: Color::Rgb(0x40, 0x1f, 0x21), ansi: Color::Reset },
    run: Role { rgb: Color::Rgb(0x6d, 0xa5, 0x98), ansi: Color::Cyan },
    run_bright: Role { rgb: Color::Rgb(0x8b, 0xbe, 0xae), ansi: Color::Cyan },
    run_mid: Role { rgb: Color::Rgb(0x3c, 0x5c, 0x59), ansi: Color::Cyan },
    run_dot: Role { rgb: Color::Rgb(0x27, 0x3c, 0x3a), ansi: Color::DarkGray },
    run_wash: Role { rgb: Color::Rgb(0x18, 0x25, 0x24), ansi: Color::Reset },
    bad: Role { rgb: Color::Rgb(0xd5, 0x92, 0xaf), ansi: Color::Magenta },
    bad_dot: Role { rgb: Color::Rgb(0x6c, 0x3d, 0x51), ansi: Color::Magenta },
    bad_wash: Role { rgb: Color::Rgb(0x2e, 0x1e, 0x25), ansi: Color::Reset },
    plan: Role { rgb: Color::Rgb(0x30, 0x24, 0x26), ansi: Color::DarkGray },
    plan_dot: Role { rgb: Color::Rgb(0x4b, 0x3c, 0x3e), ansi: Color::DarkGray },
    code_word: Role { rgb: Color::Rgb(0xb7, 0xb0, 0xdc), ansi: Color::Reset },
    code_text: Role { rgb: Color::Rgb(0x95, 0xbb, 0xd4), ansi: Color::Reset },
    code_value: Role { rgb: Color::Rgb(0xb6, 0xb9, 0x8f), ansi: Color::Reset },
    leaves: [
        Role { rgb: Color::Rgb(0x30, 0x25, 0x25), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x2c, 0x23, 0x27), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x30, 0x25, 0x25), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x22, 0x2a, 0x2a), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x30, 0x25, 0x25), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x2c, 0x23, 0x27), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0x30, 0x25, 0x25), ansi: Color::DarkGray },
    ],
};
pub const DAY: Theme = Theme {
    name: "day",
    light: true,
    ground: Role { rgb: Color::Rgb(0xf1, 0xe9, 0xdb), ansi: Color::Reset },
    shade: Role { rgb: Color::Rgb(0xde, 0xe4, 0xd7), ansi: Color::Reset },
    surface: Role { rgb: Color::Rgb(0xf8, 0xf2, 0xe7), ansi: Color::DarkGray },
    rule: Role { rgb: Color::Rgb(0xb8, 0xca, 0xc1), ansi: Color::DarkGray },
    rule_strong: Role { rgb: Color::Rgb(0x7d, 0x9a, 0x93), ansi: Color::DarkGray },
    text: Role { rgb: Color::Rgb(0x0b, 0x1f, 0x21), ansi: Color::Reset },
    text_soft: Role { rgb: Color::Rgb(0x31, 0x44, 0x46), ansi: Color::Gray },
    text_dim: Role { rgb: Color::Rgb(0x50, 0x61, 0x61), ansi: Color::DarkGray },
    corner: Role { rgb: Color::Rgb(0x7d, 0x9a, 0x93), ansi: Color::DarkGray },
    attention: Role { rgb: Color::Rgb(0x90, 0x45, 0x18), ansi: Color::Yellow },
    attention_edge: Role { rgb: Color::Rgb(0x6e, 0x35, 0x1a), ansi: Color::Yellow },
    attention_rule: Role { rgb: Color::Rgb(0xc5, 0x7e, 0x44), ansi: Color::Yellow },
    attention_vein: Role { rgb: Color::Rgb(0xe7, 0xa9, 0x68), ansi: Color::Yellow },
    attention_wash: Role { rgb: Color::Rgb(0xff, 0xc5, 0x6c), ansi: Color::DarkGray },
    place: Role { rgb: Color::Rgb(0xc5, 0x2d, 0x1f), ansi: Color::Red },
    place_edge: Role { rgb: Color::Rgb(0x83, 0x1b, 0x16), ansi: Color::Red },
    place_vein: Role { rgb: Color::Rgb(0xf8, 0xcc, 0xcb), ansi: Color::Reset },
    run: Role { rgb: Color::Rgb(0x1c, 0x6f, 0x65), ansi: Color::Cyan },
    run_bright: Role { rgb: Color::Rgb(0x10, 0x63, 0x5a), ansi: Color::Cyan },
    run_mid: Role { rgb: Color::Rgb(0x5c, 0x9d, 0x91), ansi: Color::Cyan },
    run_dot: Role { rgb: Color::Rgb(0xa4, 0xcc, 0xc2), ansi: Color::DarkGray },
    run_wash: Role { rgb: Color::Rgb(0xce, 0xe2, 0xdc), ansi: Color::Reset },
    bad: Role { rgb: Color::Rgb(0x8f, 0x28, 0x6b), ansi: Color::Magenta },
    bad_dot: Role { rgb: Color::Rgb(0xd2, 0x7f, 0xa0), ansi: Color::Magenta },
    bad_wash: Role { rgb: Color::Rgb(0xf0, 0xd7, 0xdf), ansi: Color::Reset },
    plan: Role { rgb: Color::Rgb(0xbc, 0xd9, 0xce), ansi: Color::DarkGray },
    plan_dot: Role { rgb: Color::Rgb(0xa0, 0xc2, 0xb5), ansi: Color::DarkGray },
    code_word: Role { rgb: Color::Rgb(0x4f, 0x44, 0x78), ansi: Color::Reset },
    code_text: Role { rgb: Color::Rgb(0x1c, 0x50, 0x6f), ansi: Color::Reset },
    code_value: Role { rgb: Color::Rgb(0x4c, 0x4e, 0x15), ansi: Color::Reset },
    leaves: [
        Role { rgb: Color::Rgb(0xca, 0xde, 0xd2), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0xc6, 0xdb, 0xe4), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0xca, 0xde, 0xd2), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0xca, 0xda, 0xc7), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0xca, 0xde, 0xd2), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0xca, 0xda, 0xc7), ansi: Color::DarkGray },
        Role { rgb: Color::Rgb(0xc6, 0xdb, 0xe4), ansi: Color::DarkGray },
    ],
};

/// The default first.
pub const THEMES: [&Theme; 4] = [&DUSK, &SOOT, &LAC, &DAY];
