//! One turn run only to hear an account's quota windows (ADR-0043).

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use saarthi_harness::fact::{Body, Fact, Mark, Reason};
use saarthi_harness::{Control, Launch, Signal, wire};
use saarthi_proto::event::v2::Windows;
use saarthi_proto::node::v2::Account;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::{KILL_GRACE, Spawner};
use crate::claude_api::Whose;

/// A usage probe's one turn (ADR-0043): as short as a model turn gets.
const PROBE_PROMPT: &str = "Reply with the single word ok.";

/// How long a usage probe may take before it is given up.
const PROBE_TIMEOUT: Duration = Duration::from_secs(90);

impl Spawner {
    /// One throwaway turn under `account`, for its account's quota windows (ADR-0043), on the
    /// harness's cheapest model: through the login shell in a fresh temporary directory, with
    /// an empty config directory there, so no settings, hooks or session of the node's see
    /// it; the directory is removed afterwards. Its request goes through the hub, as every
    /// session's under the hub's tokens (ADR-0051). Returns what the turn said of the windows as
    /// JSON. Only a node that runs headless sessions (spawn roots) takes probes.
    pub async fn probe(&self, account: Option<&Account>) -> Result<Windows, String> {
        let Some(token) = account.filter(|t| !t.name.is_empty()) else {
            return Err("a usage probe needs an account".into());
        };
        if self.roots.is_empty() {
            return Err("this node does not run headless sessions (no --spawn-root)".into());
        }
        let model = self.sessions.harness().probe_model().ok_or("this harness does not tell its account's windows")?;
        let state = std::env::temp_dir().join(format!("saarthi-probe-{}", uuid::Uuid::new_v4().simple()));
        let made = ["claude", "tmp", "work"].iter().try_for_each(|d| std::fs::create_dir_all(state.join(d)));
        let outcome = match made {
            Ok(()) => match self.via_hub(&token.name, Whose::Nobody) {
                Ok(hub) => self.probe_in(hub, model, &state).await,
                Err(e) => Err(e),
            },
            Err(e) => Err(format!("making {}: {e}", state.display())),
        };
        let _ = std::fs::remove_dir_all(&state);
        outcome
    }

    async fn probe_in(&self, hub: crate::claude_api::Upstream, model: &str, state: &Path) -> Result<Windows, String> {
        let socket =
            self.new_socket(crate::claude_api::socket_name()).map_err(|e| format!("the probe's API socket: {e}"))?;
        let proxy = crate::claude_api::Proxy::start(&socket, hub)
            .map_err(|e| format!("starting the probe's Claude API proxy: {e}"))?;
        let (harness, work) = (self.sessions.harness(), state.join("work"));
        let (id, cwd) = (uuid::Uuid::new_v4().to_string(), work.to_string_lossy());
        let launch = Launch { id: &id, cwd: &cwd, model, ..Default::default() };
        let (invocation, mut driver) = (harness.invocation(&launch), harness.driver(&launch));
        let mut child = crate::containment::as_in_a_terminal(&mut tokio::process::Command::new(&self.shell))
            .arg("-l")
            .arg("-c")
            .arg(r#"exec "$0" "$@""#)
            .arg(&self.claude)
            .args(invocation.args)
            .envs(invocation.env)
            .envs(harness.needs(state).env)
            .envs(harness.api_env(proxy.path()))
            .current_dir(&work)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.shell.display()))?;
        let (mut stdin, stdout) = (child.stdin.take(), child.stdout.take().expect("piped"));
        let mut say = driver.open();
        say.extend(driver.encode(Control::Prompt(PROBE_PROMPT))?.lines);
        let (mut windows, mut failed) = (None, None);
        let mut lines = BufReader::new(stdout).lines();
        let mut until = tokio::time::Instant::now() + PROBE_TIMEOUT;
        loop {
            // One that is gone already has said what it had to on its output.
            for line in say.drain(..) {
                if let Some(input) = &mut stdin {
                    let _ = input.write_all((line + "\n").as_bytes()).await;
                }
            }
            let line = match tokio::time::timeout_at(until, lines.next_line()).await {
                Ok(Ok(Some(line))) => line,
                Err(_) if stdin.is_some() => return Err("the probe turn did not finish in time".into()),
                _ => break,
            };
            for signal in driver.decode(&line) {
                match signal {
                    Signal::Say(line) => say.push(line),
                    Signal::Unfit(why) => return Err(why),
                    Signal::Fact(Fact { body: Body::Windows(w), .. }) => windows = Some(wire::windows(&w)),
                    Signal::Fact(Fact { body: Body::Mark(Mark::End { reason, reply, .. }), .. }) => {
                        if reason != Reason::Done {
                            failed = Some(reply.unwrap_or_else(|| "the turn failed".into()));
                        }
                        // Its input closed, it says what is left and ends, or is killed.
                        stdin = None;
                        until = tokio::time::Instant::now() + KILL_GRACE;
                    }
                    _ => {}
                }
            }
        }
        match (windows, failed) {
            (Some(windows), _) => Ok(windows),
            (None, Some(why)) => Err(format!("the probe turn failed: {why}")),
            (None, None) => Err("the probe turn reported no rate limits".into()),
        }
    }
}
