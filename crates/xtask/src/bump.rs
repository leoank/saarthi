//! `cargo xtask bump <version>`: the hub, the node, the command line and the app carry one
//! version, the workspace's in the root `Cargo.toml`. The crates inherit it, `flake.nix` and
//! the app's Gradle build read it there, and `Cargo.lock` is written again here.

use std::path::Path;
use std::process::Command;

type Version = [u32; 3];

pub fn run(root: &Path, to: &str) -> Result<(), String> {
    let path = root.join("Cargo.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (from, text) = bumped(&text, to)?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    // The workspace's own entries alone; no dependency moves.
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(["update", "--workspace", "--offline"])
        .current_dir(root)
        .status()
        .map_err(|e| format!("cargo update: {e}"))?;
    if !status.success() {
        return Err(format!("Cargo.toml says {to}, but cargo could not write Cargo.lock ({status})"));
    }
    println!("{from} -> {to}");
    Ok(())
}

/// The version there and the text with `to` in its place. It only goes up: Android installs
/// no app whose version code is not higher.
fn bumped(text: &str, to: &str) -> Result<(String, String), String> {
    let line = text.lines().find(|l| l.starts_with("version = ")).ok_or("no version in Cargo.toml")?;
    let from = line.trim_start_matches("version = ").trim_matches('"');
    if parse(to)? <= parse(from)? {
        return Err(format!("{to} is not above {from}"));
    }
    Ok((from.into(), text.replacen(line, &format!("version = \"{to}\""), 1)))
}

/// `major.minor.patch`, the last two below 1000: the app's version code gives each three digits.
fn parse(v: &str) -> Result<Version, String> {
    let parts: Option<Vec<u32>> = v.split('.').map(|p| p.parse().ok().filter(|n: &u32| n.to_string() == p)).collect();
    match parts.as_deref() {
        Some(&[major, minor, patch]) if minor < 1000 && patch < 1000 => Ok([major, minor, patch]),
        _ => Err(format!("{v} is not a version: major.minor.patch, the last two below 1000")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_goes_up_and_nothing_else_changes() {
        let text = "[workspace.package]\nversion = \"0.28.10\"\nedition = \"2024\"\n";
        let (from, to) = bumped(text, "0.29.0").unwrap();
        assert_eq!(
            (from.as_str(), to.as_str()),
            ("0.28.10", "[workspace.package]\nversion = \"0.29.0\"\nedition = \"2024\"\n")
        );
        for bad in ["0.28.10", "0.28.9", "0.29", "0.29.0-rc1", "0.029.0", "0.1000.0", "v0.29.0", ""] {
            assert!(bumped(text, bad).is_err(), "{bad}");
        }
    }
}
