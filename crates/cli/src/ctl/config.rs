//! Where the hub is and who this client is there: `ctl.toml`, the flags over it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub(super) fn read_secret(path: &Path) -> Result<String> {
    let s = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let s = s.trim().to_string();
    if s.is_empty() {
        bail!("{} is empty", path.display());
    }
    Ok(s)
}

/// `ctl.toml` in the saarthi config directory: the hub and the token file, so neither has to
/// be given on every call. A flag or its environment variable wins over the file.
#[derive(Debug, Default, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The hub on this machine's own network, for `--direct`.
    pub hub: Option<String>,
    pub token_file: Option<PathBuf>,
    /// The hub on its tailnet, reached through the CLI's own identity (ADR-0085); the hub's
    /// own default name and port when unset.
    pub tailnet_hub: Option<String>,
    /// The auth key the CLI's identity joins the tailnet with, the first time.
    pub tailnet_authkey_file: Option<PathBuf>,
    /// Always over this machine's own network, as `--direct`: for a hub with no tailnet.
    #[serde(default)]
    pub direct: bool,
    /// How `saarthi tui` looks (ADR-0106): `terminal`, or a theme's name.
    pub theme: Option<String>,
    /// The Hindi in its headings, where the terminal can draw it; it is there unless this is false.
    pub hindi: Option<bool>,
}

/// The hub's address on its tailnet when `tailnet_hub` is not set: the name and port the hub
/// serves its tailnets under by default.
pub const TAILNET_HUB: &str = "http://saarthi-hub:7700";

/// `$XDG_CONFIG_HOME/saarthi/ctl.toml`, else `~/.config/saarthi/ctl.toml`, on macOS too, beside
/// the token files the guide puts in `~/.config/saarthi`.
pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("saarthi/ctl.toml"))
}

impl Config {
    /// The file at `path`, or an empty config when there is none.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("reading {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// The way to the hub and the token file from the flags (or their environment
    /// variables), else from this file; `~/` in a file's path is the home directory. By
    /// default through the tailnet (`tailnet_hub`), with `direct` over this machine's network
    /// (`hub`); `--hub` names the address either way.
    pub fn resolve(
        self,
        hub: Option<String>,
        token_file: Option<PathBuf>,
        direct: bool,
        path: &Path,
    ) -> Result<(crate::route::Route, PathBuf)> {
        let missing = |what: &str, key: &str| {
            let file = path.display();
            anyhow::anyhow!("no {what}: join with an invite (`saarthi join`), pass --{what}, or set `{key}` in {file}")
        };
        let home = |p: PathBuf| match (p.strip_prefix("~"), std::env::var_os("HOME")) {
            (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
            _ => p,
        };
        let route = if direct || self.direct {
            let address = hub.or(self.hub).ok_or_else(|| missing("hub", "hub"))?;
            crate::route::Route { address, via: crate::route::Via::Direct }
        } else {
            let address = hub.or(self.tailnet_hub).unwrap_or_else(|| TAILNET_HUB.to_string());
            // The node's key on this machine, as the guide puts it, when none is named.
            let key = self
                .tailnet_authkey_file
                .map(home)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/saarthi/tailnet-authkey")));
            crate::route::Route { address, via: crate::route::Via::Agent(key) }
        };
        let token_file = home(token_file.or(self.token_file).ok_or_else(|| missing("token-file", "token_file"))?);
        Ok((route, token_file))
    }
}
