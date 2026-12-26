//! Who this machine is at its hub, in one file (ADR-0109, 7): `identity.toml`, which `saarthi join` writes into the state
//! directory, or a secrets manager puts elsewhere. The node and the command line both read it; it is read where it lies
//! and copied nowhere.

use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

/// Its name in the state directory.
pub const FILE: &str = "identity.toml";
/// What `saarthi join` keeps beside it until the hub has answered: the secrets that are to be in it.
pub const JOINING: &str = "joining.toml";

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    /// Where the hub is, `http://saarthi-hub:7700`.
    pub hub: String,
    pub name: String,
    pub person: String,
    /// The node's secret; none on a machine that has only the command line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The secret of the command line there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// To reach the hub over a tailnet by an identity of saarthi's own; without it the machine's network has the hub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailnet_key: Option<String>,
}

/// Without its secrets.
impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} of {}'s at {}", self.name, self.person, self.hub)
    }
}

/// A new secret, `sn_…` or `sc_…`: 32 random bytes, whose hash alone the hub is told.
pub fn secret(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system's random source");
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes))
}

impl Identity {
    /// The identity in a file; none when there is no such file.
    pub fn load(path: &Path) -> Result<Option<Self>> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        // The parser's words quote the line that it stopped at, which may be a secret's.
        let own = toml::from_str::<Self>(&text).ok();
        Ok(Some(own.with_context(|| format!("{} is no identity of saarthi's", path.display()))?))
    }

    /// The same of a machine that has to have a secret for its node.
    pub(crate) fn node(path: &Path) -> Result<Option<Self>> {
        let own = Self::load(path)?;
        if let Some(own) = &own {
            ensure!(own.node.is_some(), "{} has no secret for a node: invite this machine as one", path.display());
            if std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o077 != 0) {
                tracing::warn!(file = %path.display(), "others than this user can read who this machine is: chmod 600");
            }
        }
        Ok(own)
    }

    /// Writes it for this user alone, whole or not at all.
    pub fn save(&self, path: &Path) -> Result<()> {
        write_private(path, &self.text())
    }

    /// As it is in its file, its secrets among it.
    pub fn text(&self) -> String {
        toml::to_string(self).expect("strings alone")
    }
}

/// Puts a file that has a secret in the place of the one there, for this user alone.
pub fn write_private(path: &Path, text: &str) -> Result<()> {
    write_whole(path, text.as_bytes())
}

pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let write = || {
        let part = path.with_extension("part");
        let _ = std::fs::remove_file(&part);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&part, path)
    };
    write().with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_written_for_its_user_alone_and_its_secrets_are_in_no_words() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert!(Identity::load(&path).unwrap().is_none());
        let own = Identity {
            hub: "http://hub:7700".into(),
            name: "box".into(),
            person: "ank".into(),
            node: Some(secret("sn_")),
            ..Default::default()
        };
        own.save(&path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(Identity::load(&path).unwrap().unwrap() == own);
        assert_eq!(format!("{own:?}"), "box of ank's at http://hub:7700");
        assert!(!own.text().contains("client") && secret("sn_") != secret("sn_"));
        std::fs::write(&path, "hub = \"x\"\nnode = sn_secret\n").unwrap();
        let why = format!("{:#}", Identity::load(&path).unwrap_err());
        assert!(why.contains("no identity") && !why.contains("secret"), "{why}");
        // A machine that has only the command line is no node.
        Identity { node: None, client: Some("sc_x".into()), ..own }.save(&path).unwrap();
        assert!(Identity::node(&path).is_err());
    }
}
