//! `cargo xtask bump <version>`: the hub, the node, the command line and the app carry one
//! version, the workspace's in the root `Cargo.toml`. The crates inherit it, `flake.nix` and
//! the app's Gradle build read it there, and `Cargo.lock` is written again here.

use std::path::Path;
use std::process::Command;

/// The last is 0 for one that is not out yet.
type Version = [u32; 4];

pub fn run(root: &Path, to: &str) -> Result<(), String> {
    let path = root.join("Cargo.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (from, new) = bumped(&text, to)?;
    std::fs::write(&path, new).map_err(|e| format!("{}: {e}", path.display()))?;
    // The workspace's own entries alone; no dependency moves.
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(["update", "--workspace", "--offline"])
        .current_dir(root)
        .status()
        .map_err(|e| e.to_string())
        .and_then(|s| if s.success() { Ok(()) } else { Err(s.to_string()) });
    if let Err(e) = status {
        // As it was, so that the same bump can be run again.
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        return Err(format!(
            "still {from}: cargo could not write Cargo.lock ({e}); offline it needs the crates index, which `cargo fetch` gets"
        ));
    }
    println!("{from} -> {to}");
    Ok(())
}

/// The version there and the text with `to` in its place. It only goes up: Android installs
/// no app whose version code is lower.
fn bumped(text: &str, to: &str) -> Result<(String, String), String> {
    let line = text.lines().find(|l| l.starts_with("version = ")).ok_or("no version in Cargo.toml")?;
    let from = line.trim_start_matches("version = ").trim_matches('"');
    if parse(to)? <= parse(from)? {
        return Err(format!("{to} is not above {from}"));
    }
    Ok((from.into(), text.replacen(line, &format!("version = \"{to}\""), 1)))
}

/// `major.minor.patch`, the last two below 1000: the app's version code gives each three digits. With `-dev` it is the
/// release to come, not out yet.
fn parse(v: &str) -> Result<Version, String> {
    let (number, out) = v.strip_suffix("-dev").map_or((v, 1), |number| (number, 0));
    let parts: Option<Vec<u32>> =
        number.split('.').map(|p| p.parse().ok().filter(|n: &u32| n.to_string() == p)).collect();
    match parts.as_deref() {
        Some(&[major, minor, patch]) if minor < 1000 && patch < 1000 => Ok([major, minor, patch, out]),
        _ => Err(format!(
            "{v} is not a version: major.minor.patch, the last two below 1000, and -dev for one not out yet"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bump_whose_lock_cannot_be_written_leaves_the_version_and_can_be_run_again() {
        let dir = std::env::temp_dir().join(format!("saarthi-bump-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Cargo.toml");
        // A member that is not there: cargo refuses the workspace.
        let text = "[workspace]\nmembers = [\"gone\"]\n[workspace.package]\nversion = \"0.1.0\"\n";
        std::fs::write(&path, text).unwrap();
        for _ in 0..2 {
            let e = run(&dir, "0.1.1").unwrap_err();
            assert!(e.contains("could not write Cargo.lock"), "{e}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_version_goes_up_and_nothing_else_changes() {
        let text = "[workspace.package]\nversion = \"0.28.10\"\nedition = \"2024\"\n";
        let (from, to) = bumped(text, "0.29.0").unwrap();
        assert_eq!(
            (from.as_str(), to.as_str()),
            ("0.28.10", "[workspace.package]\nversion = \"0.29.0\"\nedition = \"2024\"\n")
        );
        // Between two releases it is the next one's, not out yet: above all before it and below itself.
        let (_, dev) = bumped(text, "0.29.0-dev").unwrap();
        assert!(dev.contains("version = \"0.29.0-dev\"") && bumped(&dev, "0.29.0").is_ok());
        for bad in ["0.28.12", "0.29.0-dev"] {
            assert!(bumped(&dev, bad).is_err(), "{bad}");
        }
        for bad in ["0.28.10-dev", "0.28.10", "0.28.9", "0.29", "0.29.0-rc1", "0.029.0", "0.1000.0", "v0.29.0", ""] {
            assert!(bumped(text, bad).is_err(), "{bad}");
        }
    }
}
