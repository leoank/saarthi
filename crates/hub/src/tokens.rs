//! The tokens nodes and clients call the hub with (ADR-0082), by the SHA-256 of each: the
//! token files' lines, read at start (`<name> <token>`, blank lines and `#` comments
//! ignored), and those added from the admin page, kept in the database. The name a token
//! maps to is the node's or client's identity at the hub, and the person it maps to holds
//! it. A node's line may end in `app=<client>`: the node is embedded in that app (phase
//! PHS-20261126-f3e51h item 16), as the hub records it, never as the node says.

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

/// Who a token is: its row's id, the name, the person holding it and, for a node in an
/// app, the app's client name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Holder {
    pub id: String,
    pub name: String,
    pub person: String,
    pub app: String,
    /// An invite of a machine made it (ADR-0109).
    pub machine: bool,
    /// Made in place of another of the name, which holds until this is first used.
    pub waits: bool,
}

#[derive(Debug, Default)]
pub struct Tokens {
    by_hash: RwLock<HashMap<String, Holder>>,
    /// Whose those were that are revoked, by the same hash.
    over: RwLock<HashMap<String, String>>,
}

/// The SHA-256 of a token, in hex: what the hub keeps of it.
pub fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

impl Tokens {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text)
    }

    /// A token file's lines, each the owner's, with the id `file:<first 16 hex of the hash>`.
    pub fn parse(text: &str) -> Result<Self> {
        let mut by_hash = HashMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let (Some(name), Some(token), extra, None) = (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                bail!("line {}: expected `<name> <token>` or `<name> <token> app=<client>`", n + 1);
            };
            let app = match extra {
                None => String::new(),
                Some(extra) => match extra.strip_prefix("app=") {
                    Some(app) if !app.is_empty() => app.to_string(),
                    _ => bail!("line {}: expected `app=<client>` after the token, not {extra:?}", n + 1),
                },
            };
            let h = hash(token);
            let holder = Holder {
                id: format!("file:{}", &h[..16]),
                name: name.to_string(),
                person: crate::authz::OWNER.to_string(),
                app,
                ..Default::default()
            };
            if by_hash.insert(h, holder).is_some() {
                bail!("line {}: token used twice", n + 1);
            }
        }
        Ok(Self { by_hash: RwLock::new(by_hash), ..Default::default() })
    }

    /// A file's lines are the owner's, by what they are called.
    pub(crate) fn belong_to(&self, owner: &str) {
        self.by_hash.write().unwrap().values_mut().for_each(|h| h.person = owner.into());
    }

    /// Who an `authorization` header value of `Bearer <token>` is.
    pub fn holder(&self, authorization: &str) -> Option<Holder> {
        let token = authorization.strip_prefix("Bearer ")?;
        self.by_hash.read().unwrap().get(&hash(token)).cloned()
    }

    /// The name for an `authorization` header value of `Bearer <token>`.
    pub fn name_for(&self, authorization: &str) -> Option<String> {
        self.holder(authorization).map(|h| h.name)
    }

    /// Every name a token is held under, sorted, once each.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.by_hash.read().unwrap().values().map(|h| h.name.clone()).collect();
        names.sort();
        names.dedup();
        names
    }

    /// Every token, by its hash.
    pub fn holders(&self) -> Vec<(String, Holder)> {
        self.by_hash.read().unwrap().iter().map(|(h, x)| (h.clone(), x.clone())).collect()
    }

    /// The person holding a name's tokens.
    pub fn person_of(&self, name: &str) -> Option<String> {
        self.by_hash.read().unwrap().values().find(|h| h.name == name).map(|h| h.person.clone())
    }

    /// The app a name's line says it is embedded in.
    pub fn app_of(&self, name: &str) -> Option<String> {
        self.by_hash.read().unwrap().values().find(|h| h.name == name && !h.app.is_empty()).map(|h| h.app.clone())
    }

    /// Every name with an app, and the app.
    pub fn apps(&self) -> Vec<(String, String)> {
        self.by_hash
            .read()
            .unwrap()
            .values()
            .filter(|h| !h.app.is_empty())
            .map(|h| (h.name.clone(), h.app.clone()))
            .collect()
    }

    pub fn insert(&self, hash: String, holder: Holder) {
        self.by_hash.write().unwrap().insert(hash, holder);
    }

    /// The token with this row id is in use, and what its name stands for.
    pub fn waits_no_more(&self, id: &str) {
        self.by_hash.write().unwrap().values_mut().filter(|h| h.id == id).for_each(|h| h.waits = false);
    }

    /// Takes away the token with this row id, which is over; whether there was one.
    pub fn remove(&self, id: &str) -> bool {
        let gone: Vec<_> = self.by_hash.write().unwrap().extract_if(|_, h| h.id == id).collect();
        gone.iter().for_each(|(hash, h)| self.was(hash.clone(), h.person.clone()));
        !gone.is_empty()
    }

    /// A token of that hash was this person's, until it was revoked.
    pub(crate) fn was(&self, hash: String, person: String) {
        self.over.write().unwrap().insert(hash, person);
    }

    /// Whose the token of an `authorization` header value was, if it once was good.
    pub(crate) fn once_of(&self, authorization: &str) -> Option<String> {
        self.over.read().unwrap().get(&hash(authorization.strip_prefix("Bearer ")?)).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_tokens() {
        let t = Tokens::parse("# nodes\nmac  t-mac\n\nbox t-box\n").unwrap();
        assert_eq!(t.name_for("Bearer t-mac").as_deref(), Some("mac"));
        assert_eq!(t.name_for("Bearer nope"), None);
        assert_eq!(t.name_for("t-mac"), None);
        assert_eq!(t.names(), ["box", "mac"]);
        assert_eq!(t.holder("Bearer t-box").unwrap().person, "owner");
        assert!(Tokens::parse("mac").is_err());
        assert!(Tokens::parse("a t\nb t").is_err());
    }

    #[test]
    fn a_node_s_line_may_name_its_app() {
        let t = Tokens::parse("mac t-mac\nreports-node t-r app=reports\n").unwrap();
        assert_eq!((t.app_of("reports-node").as_deref(), t.app_of("mac")), (Some("reports"), None));
        assert_eq!(t.name_for("Bearer t-r").as_deref(), Some("reports-node"));
        assert!(Tokens::parse("n t app=").is_err());
        assert!(Tokens::parse("n t owner=x").is_err());
        assert!(Tokens::parse("n t app=a b").is_err());
    }

    #[test]
    fn tokens_come_and_go_by_their_row() {
        let t = Tokens::default();
        let holder = Holder { id: "t1".into(), name: "ci".into(), person: "ana".into(), ..Default::default() };
        t.insert(hash("sc_abc"), holder.clone());
        assert_eq!(t.holder("Bearer sc_abc"), Some(holder));
        assert_eq!(t.person_of("ci").as_deref(), Some("ana"));
        assert!(t.remove("t1"));
        assert!(!t.remove("t1"));
        assert_eq!(t.holder("Bearer sc_abc"), None);
        assert_eq!((t.once_of("Bearer sc_abc").as_deref(), t.once_of("Bearer sc_ab")), (Some("ana"), None));
    }
}
