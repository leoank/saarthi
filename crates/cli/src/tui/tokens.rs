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
