//! What a session is started with beside its person's settings (ADR-0103): what it is held to, which the hub gives
//! again at each start as the harness keeps none of it, and what it is lent, which may hold secrets and is neither
//! kept nor logged.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use saarthi_harness::{Harness, Server};
use saarthi_proto::control::v2::{Bounds, Extras, McpServer, mcp_server::Way};

use crate::own_socket::VARIABLE;
use crate::refusal::Refusal;

#[derive(Clone, Default)]
pub struct Given {
    pub bounds: Bounds,
    pub extras: Extras,
    /// The directory in which it is to be, or below: that of the session in a sandbox which starts it.
    pub within: Option<PathBuf>,
}

/// The node's own server, by which a session asks its person.
const OWN: &str = "saarthi";

impl Given {
    pub fn new(bounds: &Option<Bounds>, extras: &Option<Extras>) -> Self {
        Self { bounds: bounds.clone().unwrap_or_default(), extras: extras.clone().unwrap_or_default(), within: None }
    }

    /// Whether a session may be started with it at all. A refusal names a variable or a server and never what it
    /// holds.
    pub(super) fn check(&self, harness: &dyn Harness, sandboxed: bool) -> Result<(), Refusal> {
        let tools = self.bounds.allowed_tools.iter().chain(&self.bounds.disallowed_tools);
        // As an argument, one that begins with a dash would be a flag.
        if let Some(bad) = tools.into_iter().find(|t| t.trim().is_empty() || t.starts_with('-') || t.contains('\n')) {
            return Err(Refusal::invalid(format!("not a rule for a tool: {bad:?}")));
        }
        let mut tools = self.bounds.allowed_tools.iter().chain(&self.bounds.disallowed_tools);
        if let Some(bad) = tools.find(|t| !harness.is_rule(t)) {
            let knows = match harness.is_rule("bash") {
                true => "knows a tool by its whole name alone, as bash",
                false => "has none for its tools",
            };
            return Err(Refusal::invalid(format!("{bad:?} is no rule of {}'s, which {knows}", harness.id())));
        }
        if sandboxed && self.extras != Extras::default() {
            return Err(Refusal::unsupported("extras", "a session in a sandbox is lent no variables and no servers"));
        }
        for name in self.extras.env.keys() {
            let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
            if name.is_empty() || !name.chars().all(word) || name.starts_with(|c: char| c.is_ascii_digit()) {
                return Err(Refusal::invalid(format!("not a variable's name: {name:?}")));
            }
            if name == VARIABLE {
                return Err(Refusal::invalid(format!(
                    "{name} is not a session's to be lent: it has a socket of its own"
                )));
            }
            if harness.owns(name) {
                return Err(Refusal::invalid(format!("{name} is not a session's to be lent: its account is picked")));
            }
        }
        for (name, McpServer { way }) in &self.extras.mcp_servers {
            let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
            if !(1..=64).contains(&name.len()) || !name.chars().all(word) || name == OWN {
                return Err(Refusal::invalid(format!("not a name for a server: {name:?}")));
            }
            let there = match way {
                Some(Way::Program(p)) => !p.command.is_empty(),
                Some(Way::Http(h)) => h.url.starts_with("http://") || h.url.starts_with("https://"),
                None => false,
            };
            if !there {
                return Err(Refusal::invalid(format!("the server {name} has no program and no http address")));
            }
        }
        Ok(())
    }

    /// The servers, by their names.
    pub(super) fn servers(&self) -> Vec<(String, Server)> {
        let own = |of: &std::collections::HashMap<String, String>| of.clone().into_iter().collect();
        let server = |(name, s): (&String, &McpServer)| {
            let server = match s.way.as_ref()? {
                Way::Program(p) => {
                    Server::Program { command: p.command.clone(), args: p.args.clone(), env: own(&p.env) }
                }
                Way::Http(h) => Server::Http { url: h.url.clone(), headers: own(&h.headers) },
            };
            Some((name.clone(), server))
        };
        let mut all: Vec<(String, Server)> = self.extras.mcp_servers.iter().filter_map(server).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }
}

/// A file for this user alone, gone with the session it is for.
pub(super) struct Private(PathBuf);

impl Private {
    pub(super) fn write(path: &Path, text: &str) -> std::io::Result<Self> {
        let _ = std::fs::remove_file(path);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
        let its = Self(path.to_path_buf());
        file.write_all(text.as_bytes()).map(|()| its)
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
