//! What can be done with a session, by how it came to be: one the node started and drives
//! ([`Spawned`]), one at a terminal under `saarthi run`, typed at ([`Wrapped`]), and one started by hand,
//! which has a mailbox and a pid ([`Bare`]). Everything a harness has its own words for it says itself;
//! what a kind cannot do it refuses, with why.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use saarthi_harness::{Command, Dialog, Found, Harness, Intent, Keep, Keys, Letter, Origin, Step, View};
use saarthi_proto::control::v2::State;
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;
use tokio::sync::OnceCell;
use tokio::time::Instant;

use crate::disk::Disk;
use crate::refusal::Refusal;
use crate::sessions::{PromptTarget, Sessions};
use crate::spawner::Spawner;
use crate::tasks::Written;
use crate::wrapper::{AT_DIALOG, ToWrapper, Turn, Wrappers};

/// A note for the person, empty for none, or why it was refused.
pub type Outcome = Result<String, Refusal>;

#[async_trait]
pub trait SessionControl: Send + Sync {
    async fn prompt(&self, text: &str) -> Outcome;

    async fn interrupt(&self, then: Option<&str>) -> Outcome;

    async fn kill(&self) -> Outcome;

    /// The refusal of what this session cannot be asked for from here.
    async fn not_here(&self, what: &str, why: &str) -> Refusal {
        Refusal::unsupported(what, why)
    }

    async fn set_model(&self, _model: &str, _effort: &str) -> Outcome {
        Err(self
            .not_here(
                "models",
                "the session was started outside saarthi run, so its model can only be changed at its terminal",
            )
            .await)
    }

    async fn set_mode(&self, _mode: &str) -> Outcome {
        Err(self
            .not_here(
                "modes",
                "the session was started outside saarthi run, so its mode can only be changed at its terminal",
            )
            .await)
    }

    async fn switch_account(&self, _name: &str) -> Outcome {
        Err(self.not_here(
            "account",
            "the session was started outside saarthi, under the machine's own login, so its account cannot be switched",
        ).await)
    }

    /// Answers the question it has open at its terminal, once the node no longer holds it.
    async fn answer(&self, _answers: &BTreeMap<String, Vec<String>>) -> Outcome {
        Err(self.not_here(
            "dialogs",
            "its question waits at its terminal: only a session under saarthi run can be answered from here once the \
             node no longer holds it",
        ).await)
    }

    /// The end of a background shell's output, and whether more came before it.
    /// What a background task wrote, since `from` or its end.
    async fn task_output(&self, id: &str, from: &str) -> Result<Written, Refusal>;

    fn harness(&self) -> &Arc<dyn Harness>;

    /// Which commands it takes, for a menu (ADR-0119).
    async fn commands(&self) -> Result<Vec<Command>, Refusal> {
        Err(self
            .not_here("commands", "a session that was started outside saarthi run does not say which commands it takes")
            .await)
    }

    /// No request stops one at a terminal: the agent is asked to.
    async fn stop_task(&self, id: &str) -> Outcome {
        let text = self.harness().stop_task_prompt(id).ok_or_else(|| {
            Refusal::unsupported("stop_task", "its background tasks can only be stopped at its terminal")
        })?;
        let note = self.prompt(&text).await?;
        Ok(if note.is_empty() { "asked Claude to stop it: its next turn does".to_string() } else { note })
    }
}

/// What a session is controlled through.
#[derive(Clone)]
pub struct Controls {
    pub sessions: Arc<Sessions>,
    pub spawner: Arc<Spawner>,
    pub wrappers: Arc<Wrappers>,
}

/// The sessions whose commands are asked for just now, each with the answer that all who wait for it get.
#[derive(Default)]
pub struct Asking(std::sync::Mutex<HashMap<String, Answer>>);

type Answer = Arc<OnceCell<Result<Vec<Command>, Refusal>>>;

impl Controls {
    /// Which commands a session takes. However many ask at once, it is asked once.
    pub async fn commands(&self, id: &str, by: Instant) -> Result<Vec<Command>, Refusal> {
        let answer = self.sessions.asking.0.lock().expect("not poisoned").entry(id.to_string()).or_default().clone();
        // Another of those who wait goes on where one gives up.
        let said = answer.get_or_init(async || self.of(id, by).await.commands().await).await.clone();
        // Who asks after this asks anew.
        let mut asking = self.sessions.asking.0.lock().expect("not poisoned");
        if asking.get(id).is_some_and(|now| Arc::ptr_eq(now, &answer)) {
            asking.remove(id);
        }
        said
    }

    /// What is typed at a terminal through it begins by `by`, or is not.
    pub async fn of(&self, id: &str, by: Instant) -> Box<dyn SessionControl> {
        let (c, harness, id) = (self.clone(), self.sessions.harness_of(id).await, id.to_string());
        match self.sessions.origin(&id).await {
            Origin::Spawned => Box::new(Spawned { c, harness, id }),
            Origin::Wrapped => Box::new(Wrapped { c, harness, id, by }),
            Origin::Bare => Box::new(Bare { c, harness, id }),
        }
    }

    /// A background shell's output from the file its session's records name.
    async fn output_from_file(&self, id: &str, task: &str, from: &str) -> Result<Written, Refusal> {
        match self.sessions.task_output_file(id, task).await {
            Some(path) => {
                let from = from.to_string();
                let read = tokio::task::spawn_blocking(move || crate::tasks::read_from(&path, &from)).await;
                read.map_err(|e| Refusal::from(e.to_string()))?.map_err(Refusal::from)
            }
            None => Err(Refusal::missing("no output of that background shell is known")),
        }
    }
}

struct Spawned {
    c: Controls,
    harness: Arc<dyn Harness>,
    id: String,
}

#[async_trait]
impl SessionControl for Spawned {
    fn harness(&self) -> &Arc<dyn Harness> {
        &self.harness
    }
    async fn prompt(&self, text: &str) -> Outcome {
        self.c.spawner.prompt(&self.id, text).await.map(|()| String::new())
    }
    async fn interrupt(&self, then: Option<&str>) -> Outcome {
        self.c.spawner.interrupt(&self.id, then).await.map(|()| String::new())
    }
    async fn kill(&self) -> Outcome {
        self.c.spawner.kill(&self.id).await.map(|()| String::new())
    }
    async fn set_model(&self, model: &str, effort: &str) -> Outcome {
        self.c.spawner.set_model(&self.id, model, effort).await.map(|()| String::new())
    }
    async fn set_mode(&self, mode: &str) -> Outcome {
        self.c.spawner.set_permission_mode(&self.id, mode).await.map(|()| String::new())
    }
    async fn switch_account(&self, name: &str) -> Outcome {
        self.c.spawner.switch_account(&self.id, name).await.map(|()| String::new())
    }
    async fn task_output(&self, task: &str, from: &str) -> Result<Written, Refusal> {
        // The harness gives the whole each time, and its file can be gone on from.
        if let Ok(written) = self.c.output_from_file(&self.id, task, from).await {
            return Ok(written);
        }
        let (text, cut) = self.c.spawner.task_output(&self.id, task).await?;
        Ok(Written { text, cut, ..Default::default() })
    }
    async fn commands(&self) -> Result<Vec<Command>, Refusal> {
        if !self.harness.says_commands() {
            let why = format!("{} does not say which commands it takes", self.harness.id());
            return Err(Refusal::unsupported("commands", why));
        }
        self.c.spawner.commands(&self.id).await
    }
    async fn stop_task(&self, task: &str) -> Outcome {
        self.c.spawner.stop_task(&self.id, task).await.map(|()| String::new())
    }
}

struct Wrapped {
    c: Controls,
    harness: Arc<dyn Harness>,
    id: String,
    by: Instant,
}

impl Wrapped {
    /// Types what the harness gives for `intent`.
    async fn keys(&self, intent: Intent<'_>, view: View<'_>) -> Outcome {
        let terminal = self.harness.terminal().ok_or("no keys are known for this harness's terminal")?;
        let keys = terminal.keys(intent, &view)?;
        let config = self.c.sessions.claude_dir().to_path_buf();
        type_keys(self.c.wrappers.clone(), config, self.id.clone(), keys, self.by).await
    }
}

#[async_trait]
impl SessionControl for Wrapped {
    fn harness(&self) -> &Arc<dyn Harness> {
        &self.harness
    }
    /// Typed at the terminal, so the agent sees the person's own prompt (ADR-0027).
    async fn prompt(&self, text: &str) -> Outcome {
        let note = self.keys(Intent::Prompt(text), View::default()).await?;
        self.c.sessions.prompted(&self.id).await;
        Ok(note)
    }
    /// The wrapper types the sequence itself, as it is one that must not stop halfway.
    async fn interrupt(&self, then: Option<&str>) -> Outcome {
        let then_prompt = then.map(str::to_string);
        let prompts = then_prompt.is_some();
        self.c.wrappers.command(&self.id, ToWrapper::Interrupt { then_prompt }).await?;
        if prompts {
            self.c.sessions.prompted(&self.id).await;
        }
        Ok(String::new())
    }
    async fn kill(&self) -> Outcome {
        self.c.wrappers.kill(&self.id).await.map(|()| String::new()).map_err(Refusal::from)
    }
    async fn set_model(&self, model: &str, effort: &str) -> Outcome {
        self.keys(Intent::Model { model, effort }, View::default()).await
    }
    async fn set_mode(&self, mode: &str) -> Outcome {
        let now = self.c.sessions.permission_mode(&self.id).await;
        self.keys(Intent::Mode(mode), View { mode: &now, ..Default::default() }).await
    }
    async fn switch_account(&self, name: &str) -> Outcome {
        self.c.wrappers.switch_account(&self.id, name).await.map(|()| String::new()).map_err(Refusal::from)
    }
    async fn answer(&self, answers: &BTreeMap<String, Vec<String>>) -> Outcome {
        let file = self.c.sessions.transcript_path(&self.id).await.ok_or("its transcript is not known")?;
        let open = || {
            let (harness, file) = (self.harness.clone(), file.clone());
            let read = move || harness.records().and_then(|r| crate::dialog::open_questions(r, &file));
            async { tokio::task::spawn_blocking(read).await.ok().flatten() }
        };
        let wrappers = &self.c.wrappers;
        let mut turn = wrappers.turn(&self.id, self.by).await?;
        let (call, questions) = open().await.ok_or_else(|| Refusal::missing("it has no question waiting"))?;
        let terminal = self.harness.terminal().ok_or("no keys are known for this harness's terminal")?;
        let keys = terminal.keys(Intent::Answers(answers), &View { open: &questions, ..Default::default() })?;
        if !wrappers.asks(&self.id).await {
            return Err("its question is not what waits at its terminal now".into());
        }
        if wrappers.just_answered(&self.id) || !turn.answers(&call) {
            return Err(
                "its question was answered from here already: if it still waits, answer it at its terminal".into()
            );
        }
        for (n, step) in keys.steps.into_iter().enumerate() {
            // A question by itself takes its pick at once, and the Enter that hands several in would
            // meet whatever came next.
            turn.typed().await;
            if n > 0 {
                let waits = wrappers.asks(&self.id).await;
                if open().await.is_none_or(|(id, _)| id != call) {
                    break;
                }
                if !waits {
                    return Err("its question went from its terminal before the answer was typed whole".into());
                }
            }
            press(wrappers, &mut turn, step).await?;
        }
        Ok(keys.note.to_string())
    }
    async fn commands(&self) -> Result<Vec<Command>, Refusal> {
        self.c.wrappers.list_commands(&self.id).await
    }
    async fn task_output(&self, task: &str, from: &str) -> Result<Written, Refusal> {
        self.c.output_from_file(&self.id, task, from).await
    }
}

/// Held over keys that change a file of the person's, from before it is read until it is put back: keys
/// begun in between would take what the first left there for the person's own, and leave it.
static KEEPING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A file that keys change, watched while they are typed.
struct Watched {
    _alone: tokio::sync::MutexGuard<'static, ()>,
    keep: Keep,
    file: PathBuf,
    before: String,
    since: Vec<String>,
}

impl Watched {
    fn begin(_alone: tokio::sync::MutexGuard<'static, ()>, keep: Keep, config: &Path) -> Self {
        let file = config.join(keep.file);
        let before = std::fs::read_to_string(&file).unwrap_or_default();
        Self { _alone, keep, file, before, since: Vec::new() }
    }

    fn look(&mut self) {
        let Ok(now) = std::fs::read_to_string(&self.file) else { return };
        if now != *self.since.last().unwrap_or(&self.before) {
            self.since.push(now);
        }
    }

    /// Waits at most `limit` for the harness to have saved what was typed.
    async fn saved(&mut self, limit: Duration) {
        let until = Instant::now() + limit;
        while !(self.keep.saved)(&self.before, &self.since, &self.keep.typed) && Instant::now() < until {
            tokio::time::sleep(LOOK_EVERY).await;
            self.look();
        }
    }

    fn put_back(mut self) -> std::io::Result<()> {
        self.look();
        match (self.keep.restored)(&self.before, &self.since, &self.keep.typed) {
            Some(text) => std::fs::write(&self.file, text),
            None => Ok(()),
        }
    }
}

/// Types `keys` into a wrapped session's terminal, after whatever is being typed there: up to the first
/// pause before it answers, the rest after. A file they change that is to stay as it was, under the
/// harness's directory `config`, is put back at the end.
///
/// While a dialog waits nothing is typed but its answer: the harness takes the keys for the answer,
/// claude a `1` as leave for a call and an Enter as a question's first option
/// ([[EXP-20261224-rb1yjt]]). The keys are on their way within milliseconds of the look; a dialog that
/// opens in those cannot be seen from here. A key after a pause may be for a menu the keys opened.
async fn type_keys(wrappers: Arc<Wrappers>, config: PathBuf, id: String, keys: Keys, by: Instant) -> Outcome {
    // Waited for before the turn, which others need meanwhile.
    let alone = match &keys.keep {
        Some(_) => Some(tokio::time::timeout_at(by, KEEPING.lock()).await.map_err(
            |_| "other sessions' models are being switched, one at a time: nothing was typed, try again in a moment",
        )?),
        None => None,
    };
    let mut turn = wrappers.turn(&id, by).await?;
    let mut watched = alone.zip(keys.keep).map(|(alone, keep)| Watched::begin(alone, keep, &config));
    let pause = keys.steps.iter().position(|s| matches!(s, Step::Pause(_))).unwrap_or(keys.steps.len());
    let mut steps = keys.steps;
    let rest = steps.split_off(pause);
    for step in steps {
        turn.typed().await;
        if wrappers.dialog(&id).await.is_some() {
            return Err(Refusal::state(State::Waiting, AT_DIALOG));
        }
        press(&wrappers, &mut turn, step).await?;
    }
    if !rest.is_empty() {
        tokio::spawn(async move {
            for step in rest {
                if let Step::Pause(pause) = step {
                    let until = Instant::now() + pause;
                    while Instant::now() < until {
                        tokio::time::sleep(LOOK_EVERY.min(pause)).await;
                        watched.iter_mut().for_each(Watched::look);
                    }
                    continue;
                }
                turn.typed().await;
                let sent = match wrappers.dialog(&id).await {
                    Some(Dialog::Call | Dialog::Question) => Err(AT_DIALOG.into()),
                    Some(Dialog::Menu) if matches!(step, Step::Submit(_)) => Err(AT_DIALOG.into()),
                    _ => press(&wrappers, &mut turn, step).await,
                };
                // The file is put back all the same.
                if let Err(e) = sent {
                    tracing::warn!(session = %id, error = %e, "keys for a session stopped short");
                    break;
                }
            }
            drop(turn);
            let Some(mut watched) = watched else { return };
            watched.saved(SAVED_WAIT).await;
            if let Err(e) = watched.put_back() {
                tracing::warn!(session = %id, error = %e, "could not put a harness's defaults back");
            }
        });
    }
    Ok(keys.note.to_string())
}

/// How long after the last key the harness is given to have saved what was typed.
const SAVED_WAIT: Duration = Duration::from_secs(10);

/// How often a watched file is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(50);

async fn press(wrappers: &Wrappers, turn: &mut Turn, step: Step) -> Result<(), String> {
    let what = match step {
        Step::Submit(text) => ToWrapper::Prompt { text },
        Step::Press { keys, times } => ToWrapper::Keys { keys, times },
        Step::Pause(d) => {
            tokio::time::sleep(d).await;
            return Ok(());
        }
    };
    wrappers.type_in(turn, what).await
}

struct Bare {
    c: Controls,
    harness: Arc<dyn Harness>,
    id: String,
}

#[async_trait]
impl SessionControl for Bare {
    fn harness(&self) -> &Arc<dyn Harness> {
        &self.harness
    }
    async fn prompt(&self, text: &str) -> Outcome {
        let target = self.c.sessions.prompt_target(&self.id).await?;
        let note = send_to_mailbox(&self.c.sessions, &self.id, &target, text).await?;
        // With a note it waits for the person at the terminal.
        if note.is_empty() {
            self.c.sessions.prompted(&self.id).await;
        }
        Ok(note)
    }
    async fn interrupt(&self, _then: Option<&str>) -> Outcome {
        Err(self.not_here("interrupt", "this session is not under the saarthi wrapper").await)
    }
    /// One that ended, or that ran before this node was restarted, can be gone on with: that is said first.
    async fn not_here(&self, what: &str, why: &str) -> Refusal {
        if self.c.sessions.is_live(&self.id).await {
            Refusal::unsupported(what, why)
        } else {
            Refusal::state(State::Ended, "the session has ended: this node runs nothing of it")
        }
    }
    /// SIGTERM to the pid the harness gave.
    async fn kill(&self) -> Outcome {
        let Some(pid) = self.c.sessions.pid(&self.id).await else {
            return Err(Refusal::state(State::Ended, "no running process of this session is known"));
        };
        if self.c.sessions.session_for_pid(pid).await.as_deref() != Some(&self.id) {
            return Err(Refusal::state(State::Ended, "the session has ended"));
        }
        let pid = libc::pid_t::try_from(pid).map_err(|_| "bad pid".to_string())?;
        if unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
            return Err(format!("SIGTERM to {pid}: {}", std::io::Error::last_os_error()).into());
        }
        Ok(format!("sent SIGTERM to pid {pid}; the session ends when Claude Code exits"))
    }
    async fn task_output(&self, task: &str, from: &str) -> Result<Written, Refusal> {
        self.c.output_from_file(&self.id, task, from).await
    }
}

/// Sends a prompt to the mailbox a session's harness lists for it.
async fn send_to_mailbox(sessions: &Sessions, id: &str, target: &PromptTarget, text: &str) -> Outcome {
    if text.trim().is_empty() {
        return Err(Refusal::invalid("the prompt is empty"));
    }
    let to = Found { pid: target.pid, session: id.into(), mailbox: target.socket.clone(), ..Default::default() };
    let harness = sessions.harness_of(id).await;
    let observer = harness.observer();
    let letter = observer
        .and_then(|o| o.letter(&to, sessions.claude_dir(), &target.permission_mode, text, &Disk))
        .ok_or_else(|| Refusal::unsupported("steer", "nothing from outside reaches a session of this harness"))?;
    post(&target.socket, &letter).await?;
    Ok(letter.note.to_string())
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

async fn post(mailbox: &Path, letter: &Letter) -> Result<(), String> {
    let unreachable = |e: std::io::Error| format!("the session's messaging socket: {e}");
    let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, UnixStream::connect(mailbox))
        .await
        .map_err(|_| "the session's messaging socket did not accept in time".to_string())?
        .map_err(unreachable)?;
    stream.write_all(letter.lines.as_bytes()).await.map_err(unreachable)?;
    stream.shutdown().await.map_err(unreachable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;

    #[tokio::test]
    async fn an_unreachable_mailbox_or_an_empty_prompt_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = Sessions::new(dir.path().into(), Outbox::new(1).0, CONNECT_TIMEOUT, Vec::new());
        let target =
            PromptTarget { pid: 4242, socket: dir.path().join("gone.sock"), permission_mode: "default".into() };
        assert!(send_to_mailbox(&sessions, "s1", &target, "hi").await.unwrap_err().contains("messaging socket"));
        assert!(send_to_mailbox(&sessions, "s1", &target, "  ").await.unwrap_err().contains("empty"));
    }

    /// The hub asks its own node, so an id the node does not know ran before the node was restarted: whoever asks is
    /// told that it ended and can go on with it, and not that it is one that takes no such thing.
    #[tokio::test]
    async fn what_is_asked_of_a_session_of_before_a_restart_is_refused_because_it_ended() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = Arc::new(Sessions::new(dir.path().into(), Outbox::new(1).0, CONNECT_TIMEOUT, Vec::new()));
        let spawner = Spawner::new(
            "no claude here".into(),
            "/bin/sh".into(),
            &[],
            None,
            Default::default(),
            sessions.clone(),
            None,
        );
        let pending = crate::pending::Pending::new(sessions.outbox().clone());
        let wrappers = Wrappers::new(sessions.clone(), pending, None);
        let of_before = Controls { sessions, spawner, wrappers }.of("s0", Instant::now() + CONNECT_TIMEOUT).await;
        for refused in [
            of_before.prompt("hi").await,
            of_before.interrupt(None).await,
            of_before.kill().await,
            of_before.set_model("opus", "").await,
            of_before.set_mode("plan").await,
            of_before.switch_account("work").await,
            of_before.answer(&BTreeMap::new()).await,
            of_before.stop_task("b1").await,
        ] {
            let r = refused.unwrap_err().on(Default::default());
            let ended = saarthi_proto::control::v2::WrongState { is: State::Ended.into() };
            let why = r.failure.unwrap().why;
            assert_eq!(why, Some(saarthi_proto::control::v2::failure::Why::State(ended)), "{}", r.error);
        }
    }
}
