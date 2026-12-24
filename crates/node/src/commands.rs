//! The hub's commands, carried out beside the link: those of one session one at a time, in the
//! order they came, those of no session likewise, and no session's behind another's. A command
//! waits for things outside the node (a session's answer, the shell holder), and one of them that
//! never answered would keep every command behind it: permission answers, prompts, kills. So each
//! has as long as the hub waits for its answer, from when it came, and is dropped then.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_proto::node::v1::{Command, CommandResult, command};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::link::{Parts, act};

/// How long a command has from when it came: the 15 s the hub waits (its `live.rs`), less what the
/// command and its answer take on their way.
const COMMAND_WAIT: Duration = Duration::from_secs(13);

/// How long of that it may take itself, so that one that came with it still has a turn.
const COMMAND_TAKES: Duration = Duration::from_secs(9);

/// Commands that wait, with when each came, by session.
type Waiting = HashMap<String, VecDeque<(Command, Instant)>>;

/// Commands under way and waiting; dropped, it stops them.
pub(crate) struct Commands {
    parts: Arc<Parts>,
    /// The shell holder's socket when the node offers a terminal (ADR-0078).
    holder: Option<PathBuf>,
    /// What waits behind the command under way of a session; a session with none is not here.
    waiting: Arc<Mutex<Waiting>>,
    tasks: JoinSet<()>,
}

impl Commands {
    pub(crate) fn new(parts: Arc<Parts>, holder: Option<PathBuf>) -> Self {
        Self { parts, holder, waiting: Default::default(), tasks: JoinSet::new() }
    }

    /// Takes a command that has just come: it starts now, or after those of its session before
    /// it. Its answer follows what the command itself sent.
    pub(crate) fn take(&mut self, cmd: Command) {
        while let Some(ended) = self.tasks.try_join_next() {
            ended.expect("a command panicked");
        }
        let (session, came) = (cmd.session_id.clone(), Instant::now());
        let mut waiting = self.waiting.lock().expect("not poisoned");
        if let Some(behind) = waiting.get_mut(&session) {
            behind.push_back((cmd, came));
            return;
        }
        waiting.insert(session.clone(), VecDeque::new());
        let (parts, holder, waiting) = (self.parts.clone(), self.holder.clone(), self.waiting.clone());
        self.tasks.spawn(async move {
            let mut next = Some((cmd, came));
            while let Some((cmd, came)) = next {
                let result = in_time(&cmd, came, &parts, holder.as_deref()).await;
                parts.sessions.command_result(result).await;
                let mut waiting = waiting.lock().expect("not poisoned");
                next = waiting.get_mut(&session).and_then(VecDeque::pop_front);
                if next.is_none() {
                    waiting.remove(&session);
                }
            }
        });
    }
}

/// Carries out a command that came at `came`, giving it up when its time is over.
async fn in_time(cmd: &Command, came: Instant, parts: &Parts, holder: Option<&Path>) -> CommandResult {
    // The hub has said that it failed, or is about to, and the person may have sent it again.
    if came.elapsed() >= COMMAND_WAIT {
        return failed(cmd, "the session's commands before it took too long, so the node did not start it");
    }
    let doing = act(cmd, parts, holder);
    match cmd.action {
        // Not dropped half way through starting a process. Nothing they wait for is outside the
        // node but the hub's copy of a transcript.
        Some(command::Action::Spawn(_) | command::Action::Resume(_) | command::Action::Fork(_)) => doing.await,
        _ => {
            let until = (came + COMMAND_WAIT).min(Instant::now() + COMMAND_TAKES);
            tokio::time::timeout_at(until, doing).await.unwrap_or_else(|_| {
                failed(cmd, "what it waited for on the machine did not answer, so the node gave it up")
            })
        }
    }
}

fn failed(cmd: &Command, why: &str) -> CommandResult {
    tracing::warn!(id = %cmd.id, session = %cmd.session_id, "a command failed: {why}");
    CommandResult { command_id: cmd.id.clone(), error: why.into(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;
    use saarthi_proto::node::v1::SetKeepAwake;

    #[tokio::test(start_paused = true)]
    async fn a_command_the_hub_has_given_up_on_is_not_started() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, _rx) = Outbox::new(8);
        let sessions =
            Arc::new(crate::sessions::Sessions::new(dir.path().into(), outbox.clone(), COMMAND_WAIT, vec![]));
        let pending = crate::pending::Pending::new(outbox.clone());
        let parts = Parts {
            wrappers: crate::wrapper::Wrappers::new(sessions.clone(), pending.clone(), outbox.clone(), None),
            spawner: crate::spawner::Spawner::new(
                "claude".into(),
                "/bin/sh".into(),
                &[],
                None,
                Default::default(),
                sessions.clone(),
                None,
            ),
            keep_awake: Default::default(),
            services: Default::default(),
            queue: crate::queue::Queue::new(sessions.clone()),
            uploads: dir.path().into(),
            sessions,
            pending,
        };
        let cmd =
            Command { action: Some(command::Action::SetKeepAwake(SetKeepAwake { on: true })), ..Default::default() };
        let on = || parts.keep_awake.load(std::sync::atomic::Ordering::Relaxed);
        let came = Instant::now();
        tokio::time::advance(COMMAND_WAIT).await;
        let r = in_time(&cmd, came, &parts, None).await;
        assert!(!r.ok && r.error.contains("did not start it"), "{r:?}");
        assert!(!on());
        assert!(in_time(&cmd, Instant::now(), &parts, None).await.ok);
        assert!(on());
    }
}
