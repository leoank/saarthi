//! Pre-shared tokens for nodes and clients, until the credential store holds them: a file of
//! `<name> <token>` lines, blank lines and `#` comments ignored. The name a token maps to is
//! the node's or client's identity at the hub. A node's line may end in `app=<client>`: the
//! node is embedded in that app (phase PHS-20261126-f3e51h item 16), as the hub records it,
//! never as the node says.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, bail};

#[derive(Debug, Default)]
pub struct Tokens {
    names: HashMap<String, String>,
    /// The app each name's line names, by name.
    apps: HashMap<String, String>,
}

impl Tokens {
    pub fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut this = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let (Some(name), Some(token), extra, None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
                bail!("line {}: expected `<name> <token>` or `<name> <token> app=<client>`", n + 1);
            };
            if let Some(extra) = extra {
                match extra.strip_prefix("app=") {
                    Some(app) if !app.is_empty() => this.apps.insert(name.to_string(), app.to_string()),
                    _ => bail!("line {}: expected `app=<client>` after the token, not {extra:?}", n + 1),
                };
            }
            if this.names.insert(token.to_string(), name.to_string()).is_some() {
                bail!("line {}: token used twice", n + 1);
            }
        }
        Ok(this)
    }

    /// Every name in the file.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.values().map(String::as_str)
    }

    /// The name for an `authorization` header value of `Bearer <token>`.
    pub fn name_for(&self, authorization: &str) -> Option<&str> {
        let token = authorization.strip_prefix("Bearer ")?;
        self.names.get(token).map(String::as_str)
    }

    /// The app a name's line says it is embedded in.
    pub fn app_of(&self, name: &str) -> Option<&str> {
        self.apps.get(name).map(String::as_str)
    }

    /// Every name with an app, and the app.
    pub fn apps(&self) -> impl Iterator<Item = (&str, &str)> {
        self.apps.iter().map(|(n, a)| (n.as_str(), a.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_tokens() {
        let t = Tokens::parse("# nodes\nmac  t-mac\n\nbox t-box\n").unwrap();
        assert_eq!(t.name_for("Bearer t-mac"), Some("mac"));
        assert_eq!(t.name_for("Bearer nope"), None);
        assert_eq!(t.name_for("t-mac"), None);
        assert!(Tokens::parse("mac").is_err());
        assert!(Tokens::parse("a t\nb t").is_err());
    }

    #[test]
    fn a_node_s_line_may_name_its_app() {
        let t = Tokens::parse("mac t-mac\nreports-node t-r app=reports\n").unwrap();
        assert_eq!((t.app_of("reports-node"), t.app_of("mac")), (Some("reports"), None));
        assert_eq!(t.name_for("Bearer t-r"), Some("reports-node"));
        assert!(Tokens::parse("n t app=").is_err());
        assert!(Tokens::parse("n t owner=x").is_err());
        assert!(Tokens::parse("n t app=a b").is_err());
    }
}
