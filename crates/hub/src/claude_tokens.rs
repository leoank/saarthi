//! Named Claude tokens (ADR-0039): `claude setup-token` tokens the hub reads at start from
//! `--claude-tokens`, a file of `<name> <token>` lines like the peer token files, and hands
//! to a node with a spawn or resume. Clients see names and dates, never values; the record
//! keeps a fingerprint of each so a renewed token under the same name is recognised.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::RwLock;

use anyhow::{Context, Result, bail};
use saarthi_proto::event::v2;
use sha2::{Digest, Sha256};

/// A year, the life of a `setup-token` token, from when the hub first reads it.
pub const LIFETIME_MS: i64 = 365 * 24 * 3600 * 1000;

/// How long before expiry the reminder goes out.
pub const REMIND_MS: i64 = 30 * 24 * 3600 * 1000;

/// The tokens by name: the file's, read at start, and those added from the admin page
/// (ADR-0082), which come and go while the hub runs.
#[derive(Default)]
pub struct ClaudeTokens(RwLock<BTreeMap<String, String>>);

// Never print a value, even in a debug log.
impl std::fmt::Debug for ClaudeTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.read().unwrap().keys()).finish()
    }
}

impl ClaudeTokens {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut map = BTreeMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let (Some(name), Some(token), None) = (parts.next(), parts.next(), parts.next()) else {
                bail!("line {}: expected `<name> <token>`", n + 1);
            };
            if !valid_name(name) {
                bail!("line {}: a name is letters, digits, - and _ only", n + 1);
            }
            if map.values().any(|t| t == token) {
                bail!("line {}: the same token under two names", n + 1);
            }
            if map.insert(name.to_string(), token.to_string()).is_some() {
                bail!("line {}: {name} named twice", n + 1);
            }
        }
        Ok(Self(RwLock::new(map)))
    }

    pub fn get(&self, name: &str) -> Option<String> {
        self.0.read().unwrap().get(name).cloned()
    }

    /// Every name with its token's fingerprint.
    pub fn fingerprints(&self) -> Vec<(String, String)> {
        self.0.read().unwrap().iter().map(|(n, t)| (n.clone(), fingerprint(t))).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.0.read().unwrap().keys().cloned().collect()
    }

    pub fn insert(&self, name: &str, token: &str) {
        self.0.write().unwrap().insert(name.to_string(), token.to_string());
    }

    pub fn remove(&self, name: &str) -> bool {
        self.0.write().unwrap().remove(name).is_some()
    }
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The first 16 hex digits of the token's SHA-256: enough to tell a renewed token from the
/// old one, nothing to recover it from.
pub fn fingerprint(token: &str) -> String {
    let hash = Sha256::digest(token.as_bytes());
    hash.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The windows the hub keeps of those a session or a probe reported; none when it told neither.
pub fn windows(said: &v2::Windows, time_ms: i64) -> Option<crate::db::Windows> {
    let get = |name: &str| said.windows.iter().find(|w| w.name == name);
    let (five, seven) = (get("five_hour"), get("seven_day"));
    let out = crate::db::Windows {
        time_ms,
        five_hour_pct: five.and_then(|w| w.used_pct),
        five_hour_resets_s: five.and_then(|w| w.resets_s),
        seven_day_pct: seven.and_then(|w| w.used_pct),
        seven_day_resets_s: seven.and_then(|w| w.resets_s),
    };
    (out.five_hour_pct.is_some() || out.seven_day_pct.is_some()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_refuses_what_would_be_ambiguous() {
        let t = ClaudeTokens::parse("# accounts\nwork  sk-a\n\npersonal sk-b\n").unwrap();
        assert_eq!(t.get("work").as_deref(), Some("sk-a"));
        assert_eq!(t.names(), ["personal", "work"]);
        assert_eq!(fingerprint("sk-a").len(), 16);
        assert_ne!(fingerprint("sk-a"), fingerprint("sk-b"));
        assert!(!format!("{t:?}").contains("sk-"));
        for bad in ["work", "a b c", "a t\na u", "a t\nb t", "wo/rk t"] {
            assert!(ClaudeTokens::parse(bad).is_err(), "{bad}");
        }
    }
}
