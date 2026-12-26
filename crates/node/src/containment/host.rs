//! No box: the user's own login shell, with all that the user may.

use std::path::PathBuf;
use std::process::Stdio;

use super::{Child, Containment, Prepared};

/// What of its own environment a node hands a session on the host: whose it is, where, and how they are reached on this machine.
/// All else is the login shell's to set, as in a terminal: what the node, or the app that it is embedded in, was started
/// with, its secrets among it, is not the session's (ADR-0110).
const KEPT: [&str; 22] = [
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "PATH",
    "TERM",
    "LANG",
    "TZ",
    "TMPDIR",
    "SSH_AUTH_SOCK",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_RUNTIME_DIR",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "__CF_USER_TEXT_ENCODING",
    // Where the harnesses have the user's, when that is not where it usually is.
    "CLAUDE_CONFIG_DIR",
    "PI_CODING_AGENT_DIR",
    "PI_OFFLINE",
];

/// Has a program start with those alone.
pub(crate) fn as_in_a_terminal(command: &mut tokio::process::Command) -> &mut tokio::process::Command {
    let kept =
        |name: &std::ffi::OsStr| name.to_str().is_some_and(|name| KEPT.contains(&name) || name.starts_with("LC_"));
    command.env_clear().envs(std::env::vars_os().filter(|(name, _)| kept(name)))
}

pub struct Host {
    pub shell: PathBuf,
}

#[async_trait::async_trait]
impl Containment for Host {
    async fn spawn(&self, at: &Prepared, program: &str, args: &[String]) -> Result<Child, String> {
        let mut command = tokio::process::Command::new(&self.shell);
        as_in_a_terminal(&mut command).envs(at.env.iter().map(|(k, v)| (k, v)));
        for name in &at.without {
            command.env_remove(name);
        }
        // The login's profile sets the PATH, so the launch profile's goes before it after that.
        let run = if at.path.is_empty() {
            command.args(["-l", "-c", r#"exec "$0" "$@""#]);
            command.arg(program)
        } else {
            command.args(["-l", "-c", r#"export PATH="$0:$PATH"; exec "$@""#]);
            command.arg(at.path.join(":")).arg(program)
        };
        let child = run
            .args(args)
            .current_dir(&at.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.shell.display()))?;
        Ok(Child::of(child))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// `cargo test` starts this with variables of its own, as whoever starts an app does.
    #[tokio::test]
    async fn a_session_has_nothing_of_what_the_node_was_started_with() {
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        let env = vec![("LENT".to_string(), "yes".to_string())];
        let at = Prepared { cwd: "/".into(), env, ..Default::default() };
        let mut child = Host { shell: "/bin/sh".into() }.spawn(&at, "env", &[]).await.unwrap();
        let mut said = String::new();
        child.stdout.read_to_string(&mut said).await.unwrap();
        let has = |name: &str| said.lines().any(|l| l.starts_with(&format!("{name}=")));
        assert!(has("HOME") && has("PATH") && has("LENT") && !has("CARGO_MANIFEST_DIR"), "{said}");
    }
}
