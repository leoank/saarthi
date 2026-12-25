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
    Ok(o)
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

/// What a terminal can take: the colours, each with the one of the 16 nearest its meaning, and
/// the glyphs.
fn rust(t: &Value) -> Result<String, String> {
    let mut o = format!(
        "//! {MADE}\n//! The design tokens a terminal can take (ADR-0097).\n#![allow(dead_code)]\n\nuse ratatui::style::Color;\n\n\
         /// A colour, and what stands for it on a terminal of 16.\npub struct Role {{\n    pub rgb: Color,\n    pub ansi: Color,\n}}\n\n"
    );
    for role in ROLES {
        let h = hex(t, "color", role)?.to_lowercase();
        let ansi = match t["color"][role]["$extensions"][EXT]["ansi"].as_str() {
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
            other => return Err(format!("color.{role}: {other:?} is not one of the 16 colours used")),
        };
        if let Some(d) = about(t, "color", role) {
            writeln!(o, "/// {d}").unwrap();
        }
        let name = role.replace('-', "_").to_uppercase();
        writeln!(
            o,
            "pub const {name}: Role = Role {{ rgb: Color::Rgb(0x{}, 0x{}, 0x{}), ansi: Color::{ansi} }};",
            &h[..2],
            &h[2..4],
            &h[4..]
        )
        .unwrap();
    }
    let ext = &t["$extensions"][EXT];
    o.push('\n');
    for (name, v) in glyphs(ext)? {
        writeln!(o, "pub const GLYPH_{}: &str = \"{v}\";", name.to_uppercase()).unwrap();
    }
    let frames: Vec<_> = ext["spinner"].as_str().ok_or("no spinner")?.chars().map(|c| format!("'{c}'")).collect();
    writeln!(o, "pub const SPINNER: [char; {}] = [{}];", frames.len(), frames.join(", ")).unwrap();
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
    for name in TYPE {
        let v = &t["type"][name]["$value"];
        let faces: Vec<_> = v["fontFamily"]
            .as_array()
            .ok_or(format!("type.{name} has no faces"))?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let faces: Vec<_> =
            faces.iter().map(|f| if f.contains(' ') { format!("\"{f}\"") } else { f.to_string() }).collect();
        writeln!(
            o,
            "  --type-{name}: {} {}px/{} {};",
            v["fontWeight"],
            size(&v["fontSize"]),
            v["lineHeight"],
            faces.join(", ")
        )
        .unwrap();
    }
    for (set, unit) in [("space", "px"), ("radius", "px"), ("motion", "ms")] {
        for (name, v) in group(t, set)? {
            writeln!(o, "  --{set}-{name}: {}{unit};", size(v)).unwrap();
        }
    }
    Ok(o + "}\n")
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

    /// Today's tokens and the candidates beside them (`design/candidates/`): each has every
    /// role, so any of them could take the file's place, and its text can be read.
    #[test]
    fn every_token_file_is_whole_and_its_text_has_a_contrast_of_4_5() {
        let mut files = vec![root().join("design/tokens.json")];
        files.extend(std::fs::read_dir(root().join("design/candidates")).unwrap().map(|f| f.unwrap().path()));
        for path in files {
            let t = load(&path).unwrap();
            outputs(&t).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            // A light set may be the accent alone, as today's is.
            let light = !t["light"]["bg"].is_null();
            for set in if light { vec!["color", "light"] } else { vec!["color"] } {
                let c = |role: &str| hex(&t, set, role).unwrap();
                let reads = |text: &[&str], on: &[&str]| {
                    for (a, b) in text.iter().flat_map(|a| on.iter().map(move |b| (a, b))) {
                        let r = contrast(&c(a), &c(b));
                        assert!(r >= 4.5, "{}: {set}.{a} on {b} is {r:.2}", path.display());
                    }
                };
                reads(
                    &["text", "text-soft", "text-dim"],
                    &["bg", "surface-0", "surface-1", "surface-2", "code-bg", "selection"],
                );
                let said = ["accent", "accent-core", "attention", "ok", "bad", "agents", "yajna", "machines", "nitya"];
                reads(&said, &["bg", "surface-0", "surface-1"]);
                reads(&["ok", "bad"], &["code-bg"]);
                reads(&["on-accent"], &["accent"]);
            }
        }
    }
}
