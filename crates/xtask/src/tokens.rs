//! `cargo xtask tokens`: `design/tokens.json`, the one place a colour is written (ADR-0097),
//! put into each surface's own language. The outputs are committed, so no build needs this;
//! a test holds them to the file.

use std::fmt::Write;
use std::path::Path;

use serde_json::{Map, Value};

/// Every colour role, in the order the outputs list them; a token file has all of them.
const ROLES: [&str; 22] = [
    "bg",
    "surface-0",
    "surface-1",
    "surface-2",
    "surface-3",
    "line",
    "line-strong",
    "text",
    "text-soft",
    "text-dim",
    "accent",
    "accent-core",
    "on-accent",
    "attention",
    "ok",
    "bad",
    "code-bg",
    "selection",
    "agents",
    "yajna",
    "machines",
    "nitya",
];
const TYPE: [&str; 8] = ["title", "body", "body-s", "caption", "mono-title", "mono-body", "mono-meta", "mono-label"];
/// The design's themes (ADR-0102), the default first, and the roles that each of them has.
const THEMES: [&str; 4] = ["dusk", "soot", "lac", "day"];
const THEME_ROLES: [&str; 37] = [
    "ground",
    "shade",
    "surface",
    "rule",
    "rule-strong",
    "text",
    "text-soft",
    "text-dim",
    "leaf-1",
    "leaf-2",
    "leaf-3",
    "leaf-4",
    "leaf-5",
    "leaf-6",
    "leaf-7",
    "corner",
    "attention",
    "attention-edge",
    "attention-rule",
    "attention-vein",
    "attention-wash",
    "place",
    "place-edge",
    "place-vein",
    "run",
    "run-bright",
    "run-mid",
    "run-dot",
    "run-wash",
    "bad",
    "bad-dot",
    "bad-wash",
    "plan",
    "plan-dot",
    "code-word",
    "code-text",
    "code-value",
];
const STONES: [&str; 8] = ["ash", "clay", "lilac", "moss", "plum", "sand", "sea", "slate"];
const STONE_PARTS: [&str; 4] = ["ground", "shade", "figure", "edge"];
const STYLES: [&str; 6] = ["text", "strong", "title", "figure", "hindi-headline", "hindi-line"];
const EXT: &str = "me.leoank.saarthi";
const MADE: &str = "Written by `cargo xtask tokens` from design/tokens.json; edit that.";

pub fn run(root: &Path) -> Result<(), String> {
    for (path, text) in outputs(&load(&root.join("design/tokens.json"))?)? {
        std::fs::write(root.join(path), text).map_err(|e| format!("{path}: {e}"))?;
        println!("{path}");
    }
    Ok(())
}

fn load(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Each output's path and its text.
fn outputs(t: &Value) -> Result<[(&'static str, String); 4], String> {
    Ok([
        ("android/ui/src/main/java/me/leoank/saarthi/Tokens.kt", kotlin(t)?),
        ("android/app/src/main/res/values/tokens.xml", xml(t)?),
        ("crates/cli/src/tui/tokens.rs", rust(t)?),
        ("design/tokens.css", css(t)?),
    ])
}

/// A group's tokens without its `$` keys, by size and then by name: never in the order the
/// map gives them, which is the file's or the alphabet's as `serde_json` was built.
fn group<'a>(t: &'a Value, name: &str) -> Result<Vec<(&'a str, &'a Value)>, String> {
    let g: &Map<String, Value> = t[name].as_object().ok_or(format!("no group {name}"))?;
    let mut all: Vec<_> =
        g.iter().filter(|(k, _)| !k.starts_with('$')).map(|(k, v)| (k.as_str(), &v["$value"])).collect();
    all.sort_by(|a, b| size(a.1).total_cmp(&size(b.1)).then(a.0.cmp(b.0)));
    Ok(all)
}

/// A dimension's, a duration's or a bare number.
fn size(v: &Value) -> f64 {
    v["value"].as_f64().or(v.as_f64()).unwrap_or(0.0)
}

/// A colour's hex digits. The format wants the components as well, so the two must agree.
fn hex(t: &Value, set: &str, role: &str) -> Result<String, String> {
    let v = &t[set][role]["$value"];
    let hex = v["hex"]
        .as_str()
        .and_then(|h| h.strip_prefix('#'))
        .filter(|h| h.len() == 6)
        .ok_or(format!("{set}.{role} has no hex"))?;
    let bytes = u32::from_str_radix(hex, 16).map_err(|e| format!("{set}.{role}: {e}"))?.to_be_bytes();
    for (i, b) in bytes[1..].iter().enumerate() {
        let c = v["components"][i].as_f64().ok_or(format!("{set}.{role} has no components"))?;
        if (c * 255.0).round() != f64::from(*b) {
            let want: Vec<_> = bytes[1..].iter().map(|b| format!("{:.4}", f64::from(*b) / 255.0)).collect();
            return Err(format!("{set}.{role}: the components are not #{hex}, which is [{}]", want.join(", ")));
        }
    }
    Ok(hex.to_uppercase())
}

fn about<'a>(t: &'a Value, set: &str, role: &str) -> Option<&'a str> {
    t[set][role]["$description"].as_str()
}

/// What a role of the themes is for, which is the same in all of them.
fn theme_about<'a>(t: &'a Value, role: &str) -> &'a Value {
    &t["theme"]["$extensions"][EXT]["roles"][role]
}

/// `text-soft` as `textSoft`.
fn camel(name: &str) -> String {
    let name = pascal(name);
    name[..1].to_lowercase() + &name[1..]
}

/// The theme's roles but for the leaves, which every surface wants as a list.
fn plain_roles() -> impl Iterator<Item = &'static str> {
    THEME_ROLES.into_iter().filter(|r| !r.starts_with("leaf-"))
}

fn leaves() -> impl Iterator<Item = &'static str> {
    THEME_ROLES.into_iter().filter(|r| r.starts_with("leaf-"))
}

/// `text-soft` as `TextSoft`.
fn pascal(name: &str) -> String {
    name.split('-').map(|p| p[..1].to_uppercase() + &p[1..]).collect()
}

fn kotlin(t: &Value) -> Result<String, String> {
    let mut o = format!(
        "// {MADE}\npackage me.leoank.saarthi\n\nimport androidx.compose.ui.graphics.Color\nimport androidx.compose.ui.text.TextStyle\n\
         import androidx.compose.ui.text.font.FontWeight\nimport androidx.compose.ui.unit.dp\nimport androidx.compose.ui.unit.em\n\
         import androidx.compose.ui.unit.sp\n\n/** The design tokens (ADR-0097). */\nobject Tokens {{\n"
    );
    for role in ROLES {
        if let Some(d) = about(t, "color", role) {
            writeln!(o, "    /** {d} */").unwrap();
        }
        writeln!(o, "    val {} = Color(0xFF{})", pascal(role), hex(t, "color", role)?).unwrap();
    }
    writeln!(
        o,
        "\n    /** The accent on a light surface. */\n    val LightAccent = Color(0xFF{})",
        hex(t, "light", "accent")?
    )
    .unwrap();
    o += "\n    /** How much of a colour a tint has. */\n    object Tint {\n";
    for (name, v) in group(t, "tint")? {
        writeln!(o, "        const val {} = {}f", pascal(name), size(v)).unwrap();
    }
    o += "    }\n\n    object Type {\n";
    for name in TYPE {
        let v = &t["type"][name]["$value"];
        let face = if name.starts_with("mono") { "fontFamily = Mono, " } else { "" };
        let (fs, w, lh) = (size(&v["fontSize"]), &v["fontWeight"], &v["lineHeight"]);
        writeln!(
            o,
            "        val {} = TextStyle({face}fontSize = {fs}.sp, fontWeight = FontWeight.W{w}, lineHeight = {lh}.em)",
            pascal(name)
        )
        .unwrap();
    }
    o += "    }\n\n    object Space {\n";
    for (name, v) in group(t, "space")? {
        writeln!(o, "        val X{name} = {}.dp", size(v)).unwrap();
    }
    o += "    }\n\n    object Radius {\n";
    for (name, v) in group(t, "radius")? {
        writeln!(o, "        val {} = {}.dp", pascal(name), size(v)).unwrap();
    }
    o += "    }\n\n    /** Milliseconds, and the springs as damping and stiffness. */\n    object Motion {\n";
    for (name, v) in group(t, "motion")? {
        writeln!(o, "        const val {} = {}", pascal(name), size(v)).unwrap();
    }
    let ext = &t["$extensions"][EXT];
    let ease: Vec<String> = ext["ease"].as_array().ok_or("no ease")?.iter().map(|n| format!("{n}f")).collect();
    writeln!(
        o,
        "        /** The one curve, as the two points of a Bézier. */\n        val Ease = floatArrayOf({})",
        ease.join(", ")
    )
    .unwrap();
    for name in ["spatial", "effects"] {
        let s = &ext["springs"][name];
        writeln!(
            o,
            "        const val {0}Damping = {1}f\n        const val {0}Stiffness = {2}f",
            pascal(name),
            s["damping"],
            s["stiffness"]
        )
        .unwrap();
    }
    o += "    }\n\n    object Glyph {\n";
    for (name, v) in glyphs(ext)? {
        writeln!(o, "        const val {} = \"{v}\"", pascal(name)).unwrap();
    }
    writeln!(o, "        const val Spinner = {}\n    }}\n}}", ext["spinner"]).unwrap();
    o += &kotlin_design(t)?;
    Ok(o)
}

/// The design's themes, seals, distances and type (ADR-0102).
fn kotlin_design(t: &Value) -> Result<String, String> {
    let mut o = String::from(
        "\n/** A theme of the design (ADR-0102, docs/design). */\ndata class Palette(\n    val name: String,\n    val light: Boolean,\n",
    );
    for role in plain_roles() {
        if let Some(d) = theme_about(t, role)["about"].as_str() {
            writeln!(o, "    /** {d} */").unwrap();
        }
        writeln!(o, "    val {}: Color,", camel(role)).unwrap();
    }
    o += "    /** The seven leaves of a border, in their order. */\n    val leaves: List<Color>,\n    /** The seals' stones by name. */\n    val stones: Map<String, Stone>,\n)\n\n";
    o += "/** What a machine's seal is drawn in. */\nclass Stone(val ground: Color, val shade: Color, val figure: Color, val edge: Color)\n\nobject Palettes {\n";
    for time in ["night", "day"] {
        writeln!(o, "    private val {time} = mapOf(").unwrap();
        for stone in STONES {
            let parts: Result<Vec<_>, _> =
                STONE_PARTS.iter().map(|p| hex(&t["seal"], time, &format!("{stone}-{p}"))).collect();
            let parts: Vec<_> = parts?.iter().map(|h| format!("Color(0xFF{h})")).collect();
            writeln!(o, "        \"{stone}\" to Stone({}),", parts.join(", ")).unwrap();
        }
        o += "    )\n";
    }
    for name in THEMES {
        let light = name == "day";
        writeln!(o, "    val {} = Palette(\n        name = \"{name}\",\n        light = {light},", pascal(name))
            .unwrap();
        for role in plain_roles() {
            writeln!(o, "        {} = Color(0xFF{}),", camel(role), hex(&t["theme"], name, role)?).unwrap();
        }
        let leaves: Result<Vec<_>, _> =
            leaves().map(|r| hex(&t["theme"], name, r).map(|h| format!("Color(0xFF{h})"))).collect();
        writeln!(
            o,
            "        leaves = listOf({}),\n        stones = {},\n    )",
            leaves?.join(", "),
            if light { "day" } else { "night" }
        )
        .unwrap();
    }
    let all: Vec<_> = THEMES.iter().map(|n| pascal(n)).collect();
    writeln!(o, "\n    /** The default first. */\n    val All = listOf({})\n}}", all.join(", ")).unwrap();
    o += "\n/** The distances that may stand between two lines, rules or edges, and the phone's vertical lines from the left edge. */\nobject Step {\n";
    for (name, v) in group(t, "step")? {
        writeln!(o, "    val X{name} = {}.dp", size(v)).unwrap();
    }
    for (name, v) in group(t, "guide")? {
        writeln!(o, "    val {} = {}.dp", pascal(name), size(v)).unwrap();
    }
    o += "}\n\n/** The design's type but for its faces, IBM Plex Mono and, for the Hindi, Anek Devanagari, which the app has yet to carry. */\nobject Style {\n";
    for name in STYLES {
        let v = &t["style"][name]["$value"];
        let (fs, w, lh) = (size(&v["fontSize"]), &v["fontWeight"], &v["lineHeight"]);
        writeln!(
            o,
            "    val {} = TextStyle(fontSize = {fs}.sp, fontWeight = FontWeight.W{w}, lineHeight = {lh}.em)",
            pascal(name)
        )
        .unwrap();
    }
    Ok(o + "}\n")
}

fn glyphs(ext: &Value) -> Result<Vec<(&str, &str)>, String> {
    let all = ext["glyphs"].as_object().ok_or("no glyphs")?;
    let mut all: Vec<_> = all.iter().filter_map(|(k, v)| Some((k.as_str(), v.as_str()?))).collect();
    all.sort_unstable();
    Ok(all)
}

/// The colours alone: what Android's resources cannot take from Kotlin, such as the icon's.
fn xml(t: &Value) -> Result<String, String> {
    let mut o = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- {MADE} -->\n<resources>\n");
    for role in ROLES {
        writeln!(o, "    <color name=\"{}\">#{}</color>", role.replace('-', "_"), hex(t, "color", role)?).unwrap();
    }
    Ok(o + "</resources>\n")
}

/// One of a terminal's 16, as ratatui names it.
fn ansi(v: &Value) -> Result<&'static str, String> {
    Ok(match v.as_str() {
        Some("reset") => "Reset",
        Some("black") => "Black",
        Some("red") => "Red",
        Some("green") => "Green",
        Some("yellow") => "Yellow",
        Some("blue") => "Blue",
        Some("magenta") => "Magenta",
        Some("cyan") => "Cyan",
        Some("gray") => "Gray",
        Some("darkgray") => "DarkGray",
        other => return Err(format!("{other:?} is not one of the 16 colours used")),
    })
}

/// `RRGGBB` as ratatui takes it.
fn rgb(hex: &str) -> String {
    let h = hex.to_lowercase();
    format!("Color::Rgb(0x{}, 0x{}, 0x{})", &h[..2], &h[2..4], &h[4..])
}

/// The design's themes for a terminal (ADR-0102).
fn rust_design(t: &Value) -> Result<String, String> {
    let role = |name: &str, role: &str| -> Result<String, String> {
        let ansi = ansi(&theme_about(t, role)["ansi"]).map_err(|e| format!("theme's {role}: {e}"))?;
        Ok(format!("Role {{ rgb: {}, ansi: Color::{ansi} }}", rgb(&hex(&t["theme"], name, role)?)))
    };
    let mut o = String::from(
        "\n/// A theme of the design (ADR-0102, docs/design).\npub struct Theme {\n    pub name: &'static str,\n    pub light: bool,\n",
    );
    for r in plain_roles() {
        if let Some(d) = theme_about(t, r)["about"].as_str() {
            writeln!(o, "    /// {d}").unwrap();
        }
        writeln!(o, "    pub {}: Role,", r.replace('-', "_")).unwrap();
    }
    o += "    /// The seven leaves of a border, in their order.\n    pub leaves: [Role; 7],\n}\n\n";
    for name in THEMES {
        writeln!(
            o,
            "pub const {}: Theme = Theme {{\n    name: \"{name}\",\n    light: {},",
            name.to_uppercase(),
            name == "day"
        )
        .unwrap();
        for r in plain_roles() {
            writeln!(o, "    {}: {},", r.replace('-', "_"), role(name, r)?).unwrap();
        }
        o += "    leaves: [\n";
        for r in leaves() {
            writeln!(o, "        {},", role(name, r)?).unwrap();
        }
        o += "    ],\n};\n";
    }
    let all: Vec<_> = THEMES.iter().map(|n| format!("&{}", n.to_uppercase())).collect();
    writeln!(o, "\n/// The default first.\npub const THEMES: [&Theme; {}] = [{}];", THEMES.len(), all.join(", "))
        .unwrap();
    Ok(o)
}

/// What a terminal can take: the colours, each with the one of the 16 nearest its meaning, and
/// the glyphs.
fn rust(t: &Value) -> Result<String, String> {
    let mut o = format!(
        "//! {MADE}\n//! The design tokens a terminal can take (ADR-0097).\n#![allow(dead_code)]\n\nuse ratatui::style::Color;\n\n\
         /// A colour, and what stands for it on a terminal of 16.\npub struct Role {{\n    pub rgb: Color,\n    pub ansi: Color,\n}}\n\n"
    );
    for role in ROLES {
        let rgb = rgb(&hex(t, "color", role)?);
        let ansi = ansi(&t["color"][role]["$extensions"][EXT]["ansi"]).map_err(|e| format!("color.{role}: {e}"))?;
        if let Some(d) = about(t, "color", role) {
            writeln!(o, "/// {d}").unwrap();
        }
        let name = role.replace('-', "_").to_uppercase();
        writeln!(o, "pub const {name}: Role = Role {{ rgb: {rgb}, ansi: Color::{ansi} }};").unwrap();
    }
    let ext = &t["$extensions"][EXT];
    o.push('\n');
    for (name, v) in glyphs(ext)? {
        writeln!(o, "pub const GLYPH_{}: &str = \"{v}\";", name.to_uppercase()).unwrap();
    }
    let frames: Vec<_> = ext["spinner"].as_str().ok_or("no spinner")?.chars().map(|c| format!("'{c}'")).collect();
    writeln!(o, "pub const SPINNER: [char; {}] = [{}];", frames.len(), frames.join(", ")).unwrap();
    o += &rust_design(t)?;
    Ok(o)
}

fn css(t: &Value) -> Result<String, String> {
    let mut o = format!("/* {MADE} */\n:root {{\n");
    for role in ROLES {
        writeln!(o, "  --color-{role}: #{};", hex(t, "color", role)?.to_lowercase()).unwrap();
    }
    for role in ["accent", "on-accent"] {
        writeln!(o, "  --color-light-{role}: #{};", hex(t, "light", role)?.to_lowercase()).unwrap();
    }
    for (name, v) in group(t, "tint")? {
        writeln!(o, "  --tint-{name}: {:.0}%;", size(v) * 100.0).unwrap();
    }
    for (set, names) in [("type", &TYPE[..]), ("style", &STYLES[..])] {
        for name in names {
            let v = &t[set][*name]["$value"];
            let faces = v["fontFamily"].as_array().ok_or(format!("{set}.{name} has no faces"))?;
            let faces = faces.iter().filter_map(Value::as_str);
            let faces: Vec<_> = faces.map(|f| if f.contains(' ') { format!("\"{f}\"") } else { f.into() }).collect();
            let (weight, px, line) = (&v["fontWeight"], size(&v["fontSize"]), &v["lineHeight"]);
            writeln!(o, "  --{set}-{name}: {weight} {px}px/{line} {};", faces.join(", ")).unwrap();
        }
    }
    for (set, unit) in [("space", "px"), ("step", "px"), ("guide", "px"), ("radius", "px"), ("motion", "ms")] {
        for (name, v) in group(t, set)? {
            writeln!(o, "  --{set}-{name}: {}{unit};", size(v)).unwrap();
        }
    }
    o += "}\n";
    for name in THEMES {
        let page = if name == THEMES[0] { ":root, " } else { "" };
        writeln!(o, "{page}[data-theme=\"{name}\"] {{").unwrap();
        for role in THEME_ROLES {
            writeln!(o, "  --theme-{role}: #{};", hex(&t["theme"], name, role)?.to_lowercase()).unwrap();
        }
        let time = if name == "day" { "day" } else { "night" };
        for (stone, part) in STONES.iter().flat_map(|s| STONE_PARTS.iter().map(move |p| (s, p))) {
            let role = format!("{stone}-{part}");
            writeln!(o, "  --seal-{role}: #{};", hex(&t["seal"], time, &role)?.to_lowercase()).unwrap();
        }
        o += "}\n";
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap()
    }

    #[test]
    fn the_outputs_are_what_the_tokens_say() {
        for (path, text) in outputs(&load(&root().join("design/tokens.json")).unwrap()).unwrap() {
            let there = std::fs::read_to_string(root().join(path)).unwrap_or_default();
            assert!(there == text, "{path} is not what design/tokens.json says: run cargo xtask tokens");
        }
    }

    #[test]
    fn a_colour_whose_two_spellings_differ_is_refused() {
        let mut t = load(&root().join("design/tokens.json")).unwrap();
        t["color"]["accent"]["$value"]["hex"] = "#ff0000".into();
        assert!(outputs(&t).unwrap_err().contains("[1.0000, 0.0000, 0.0000]"));
    }

    /// The contrast of two colours as WCAG counts it, from 1 to 21.
    fn contrast(a: &str, b: &str) -> f64 {
        let light = |hex: &str| {
            let part = |i: usize| {
                let c = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(0) + 0.7152 * part(2) + 0.0722 * part(4)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Lightness, chroma and hue as OKLCH has them.
    fn oklch(hex: &str) -> (f64, f64, f64) {
        let part = |i: usize| {
            let c = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let (r, g, b) = (part(0), part(2), part(4));
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let y = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
        let z = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
        (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, y.hypot(z), z.atan2(y).to_degrees())
    }

    /// The limits of docs/design/README.md, which every theme keeps: text that is read, a
    /// ground nearly without colour, an ornament that is felt before it is seen, and three
    /// reds that are not each other.
    #[test]
    fn every_theme_keeps_the_designs_limits() {
        let t = load(&root().join("design/tokens.json")).unwrap();
        for name in THEMES {
            let c = |role: &str| hex(&t["theme"], name, role).unwrap();
            let between = |a: &str, b: &str, least: f64, most: f64| {
                let r = contrast(&c(a), &c(b));
                assert!((least..=most).contains(&r), "{name}: {a} on {b} is {r:.2}, not {least} to {most}");
            };
            for on in ["ground", "shade", "surface"] {
                for text in ["text", "text-soft", "text-dim"] {
                    between(text, on, 4.5, 21.0);
                }
            }
            for said in ["attention", "run", "run-bright", "bad"] {
                between(said, "ground", 4.5, 21.0);
            }
            between("run-bright", "run-wash", 4.5, 21.0);
            between("bad", "bad-wash", 4.5, 21.0);
            // Code is read on the page, in a fence and on a changed line; and none of its colours is a message.
            for part in ["code-word", "code-text", "code-value"] {
                for on in ["ground", "surface", "run-wash", "bad-wash"] {
                    between(part, on, 6.0, 9.5);
                }
                assert!(oklch(&c(part)).1 <= 0.09, "{name}: {part} is loud");
            }
            // The three texts are three steps.
            assert!(contrast(&c("text"), &c("text-soft")) >= 1.5, "{name}: two texts are one");
            assert!(contrast(&c("text-soft"), &c("text-dim")) >= 1.5, "{name}: two texts are one");
            for i in 1..=7 {
                between(&format!("leaf-{i}"), "ground", 1.1, 1.45);
            }
            between("rule", "ground", 1.3, 1.6);
            // To three places: the eye does not see the fourth.
            let chroma = (oklch(&c("ground")).1 * 1000.0).round() / 1000.0;
            let most = if name == "day" { 0.022 } else { 0.005 };
            assert!(chroma <= most, "{name}: the ground's chroma is {chroma:.4}, over {most}");
            // Place and failure: a step of lightness between them, or a ninth of the circle of hues.
            let (place, bad) = (oklch(&c("place")), oklch(&c("bad")));
            let turn = (place.2 - bad.2).rem_euclid(360.0);
            let turn = turn.min(360.0 - turn);
            assert!((place.0 - bad.0).abs() >= 0.12 || turn >= 40.0, "{name}: place and bad are too near");
        }
    }

    /// Today's roles, until no code reads them: each is read on today's surfaces, and says
    /// which of the themes' roles takes its place.
    #[test]
    fn todays_roles_are_read_and_name_what_takes_their_place() {
        let t = load(&root().join("design/tokens.json")).unwrap();
        let c = |role: &str| hex(&t, "color", role).unwrap();
        for on in ["bg", "surface-0", "surface-1"] {
            for role in ["text", "text-soft", "text-dim", "accent", "attention", "ok", "bad"] {
                let r = contrast(&c(role), &c(on));
                assert!(r >= 4.5, "{role} on {on} is {r:.2}");
            }
        }
        for role in ROLES {
            let next = t["color"][role]["$extensions"][EXT]["becomes"].as_array().unwrap();
            assert!(!next.is_empty(), "{role} becomes nothing");
            for n in next {
                assert!(THEME_ROLES.contains(&n.as_str().unwrap()), "{role} becomes {n}, which no theme has");
            }
        }
    }
}
