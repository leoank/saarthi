//! The hub's commands, carried out beside the link: those of one session one at a time, in the
//! order they came, those of no session likewise, and no session's behind another's. A command
//! waits for things outside the node (a session's answer, the shell holder), and one of them that
//! never answered would keep every command behind it: permission answers, prompts, kills. So each
//! has as long as the hub waits for its answer, from when it came, and is dropped then. What stops a
//! session or lets it go on, a kill, an interrupt, an answer, does not wait in line at all.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saarthi_proto::control::v2::Cursor;
use saarthi_proto::node::v2::{Command, CommandResult, command};
use tokio::sync::oneshot;
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::asked::{Asked, Known};
use crate::link::{Parts, act, own};
use crate::refusal::Refusal;

/// How long a command has from when it came: the 15 s the hub waits (its `live.rs`), less what the
/// command and its answer take on their way.
const COMMAND_WAIT: Duration = Duration::from_secs(13);

/// How long of that it may take itself, so that one that came with it still has a turn.
const COMMAND_TAKES: Duration = Duration::from_secs(9);
/// How long the turn of what runs may be on its way when a prompt has to wait for it.
const TURN_COMES: Duration = Duration::from_millis(1500);

/// The commands of a session one at a time.
struct Line {
    /// The one under way starts the session.
    starts: bool,
    /// Those that wait, with when each came.
    behind: VecDeque<(Command, Instant, To)>,
}

impl Line {
    fn starting(&self) -> bool {
        self.starts || self.behind.iter().any(|(c, ..)| starts(c))
    }
}

/// Whether a command starts its session, or starts it again.
fn starts(cmd: &Command) -> bool {
    use command::Action::*;
    matches!(cmd.action, Some(Spawn(_) | Resume(_) | Fork(_)))
}

/// Whether a command starts at once, beside those of its session before it. A kill or an interrupt
/// is for what the session does now, and what is ahead may be what it does not answer. An answer to
/// a held request types nothing. Keys, an interrupt's or an answer's, have their turn at the
/// terminal ([`crate::wrapper::Turn`]).
fn at_once(cmd: &Command) -> bool {
    use command::Action::*;
    matches!(cmd.action, Some(Kill(_) | Interrupt(_) | Resolve(_) | AnswerQuestion(_)))
}

/// Whether a command only asks, and whoever may read the session may ask: it is never in the line of its session, where it would
/// hold up what its person sends. Many who ask at once are answered at once ([`crate::control::Controls::commands`]).
fn asks(cmd: &Command) -> bool {
    matches!(cmd.action, Some(command::Action::ListCommands(_)))
}

/// Whether a command makes something that a second one would make again. Its answer is remembered.
fn makes(cmd: &Command) -> bool {
    use command::Action::*;
    match &cmd.action {
        Some(Spawn(_) | Resume(_) | Fork(_) | Prompt(_)) => true,
        Some(Interrupt(i)) => i.then_prompt.is_some(),
        _ => false,
    }
}

/// Commands under way and waiting; dropped, it stops them.
pub(crate) struct Commands {
    parts: Arc<Parts>,
    /// The shell holder's socket when the node offers a terminal (ADR-0078).
    holder: Option<PathBuf>,
    /// By session; one with no command under way is not here.
    lines: Arc<Mutex<HashMap<String, Line>>>,
    asked: Arc<Asked>,
    tasks: Mutex<JoinSet<()>>,
}

/// Who asked for a command, and hears what it came to.
enum To {
    Hub,
    /// Somebody at the machine itself, with the labels of a session that is to start.
    Here(oneshot::Sender<CommandResult>, Labels),
}

type Labels = HashMap<String, String>;

impl To {
    fn labels(&self) -> Option<&Labels> {
        if let Self::Here(_, labels) = self { Some(labels) } else { None }
    }

    async fn hears(self, parts: &Parts, result: CommandResult) {
        match self {
            Self::Hub => parts.sessions.command_result(result).await,
            // It may have hung up.
            Self::Here(to, _) => drop(to.send(result)),
        }
    }
}

impl Commands {
    /// With what was asked of an earlier run, kept in `asked`.
    pub(crate) fn new(parts: Arc<Parts>, holder: Option<PathBuf>, asked: Option<PathBuf>) -> Self {
        let asked = Arc::new(Asked::kept_in(asked));
        Self { parts, holder, lines: Default::default(), asked, tasks: Default::default() }
    }

    /// Takes a command of the hub's that has just come: it starts now, or after those of its session before
    /// it. Its answer follows what the command itself sent.
    pub(crate) fn take(&self, cmd: Command) {
        self.go(cmd, To::Hub);
    }

    /// Carries out what somebody at the machine asked for, in the same lines and once with what the hub asks for: what
    /// it came to.
    pub(crate) async fn ask(&self, cmd: Command, labels: Labels) -> CommandResult {
        let (to, said) = oneshot::channel();
        let id = cmd.id.clone();
        self.go(cmd, To::Here(to, labels));
        said.await.unwrap_or_else(|_| {
            let result = CommandResult { command_id: id, ..Default::default() };
            Refusal::unsure("the node is stopping").on(result)
        })
    }

    pub(crate) fn asked(&self) -> &Asked {
        &self.asked
    }

    fn go(&self, cmd: Command, to: To) {
        let mut tasks = self.tasks.lock().expect("not poisoned");
        while let Some(ended) = tasks.try_join_next() {
            ended.expect("a command panicked");
        }
        let came = Instant::now();
        let (parts, holder, asked) = (self.parts.clone(), self.holder.clone(), self.asked.clone());
        if makes(&cmd) {
            let breaks = matches!(cmd.action, Some(command::Action::Interrupt(_)));
            let own = parts.sessions.outbox().ids().own(&cmd.session_id).unwrap_or_default();
            let place = parts.sessions.outbox().heard().before_a_prompt(&own, breaks);
            match asked.take(&cmd, place) {
                Known::New => {}
                Known::UnderWay => {
                    tasks.spawn(async move { to.hears(&parts, asked.over(&cmd.id).await).await });
                    return;
                }
                Known::Said(answer) => {
                    tasks.spawn(async move { to.hears(&parts, *answer).await });
                    return;
                }
                Known::Another => {
                    let why = Refusal::invalid("something else was asked for by this request_id: take another");
                    let result = failed(&cmd, why);
                    tasks.spawn(async move { to.hears(&parts, result).await });
                    return;
                }
            }
        }
        let cmd = own(cmd, parts.sessions.outbox().ids());
        let session = cmd.session_id.clone();
        let mut lines = self.lines.lock().expect("not poisoned");
        let line = lines.get_mut(&session);
        // Before the session is there it cannot be stopped, and would start after it had been.
        let starting = line.as_ref().is_some_and(|l| l.starting());
        if asks(&cmd) {
            let lines = self.lines.clone();
            tasks.spawn(async move {
                // One that takes too long is told so by `done`.
                while came.elapsed() < COMMAND_WAIT
                    && lines.lock().expect("not poisoned").get(&session).is_some_and(Line::starting)
                {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                let result = asked.learn(done(&cmd, came, &parts, holder.as_deref(), to.labels(), &asked).await);
                to.hears(&parts, result).await;
            });
            return;
        }
        if at_once(&cmd) && !starting {
            tasks.spawn(async move {
                let result = asked.learn(done(&cmd, came, &parts, holder.as_deref(), to.labels(), &asked).await);
                to.hears(&parts, result).await;
            });
            return;
        }
        if let Some(line) = line {
            line.behind.push_back((cmd, came, to));
            return;
        }
        lines.insert(session.clone(), Line { starts: starts(&cmd), behind: VecDeque::new() });
        let lines = self.lines.clone();
        tasks.spawn(async move {
            let mut next = Some((cmd, came, to));
            while let Some((cmd, came, to)) = next {
                let result = asked.learn(done(&cmd, came, &parts, holder.as_deref(), to.labels(), &asked).await);
                to.hears(&parts, result).await;
                let mut lines = lines.lock().expect("not poisoned");
                let line = lines.get_mut(&session).expect("there while a command is under way");
                next = line.behind.pop_front();
                match &next {
                    Some((cmd, ..)) => line.starts = starts(cmd),
                    None => drop(lines.remove(&session)),
                }
            }
        });
    }
}

/// Carries out a command, and says where to wait from for a prompt that was queued though nobody asked for that.
async fn done(
    cmd: &Command,
    came: Instant,
    parts: &Parts,
    holder: Option<&Path>,
    labels: Option<&Labels>,
    asked: &Asked,
) -> CommandResult {
    let heard = parts.sessions.outbox().heard();
    let over = heard.cursor(&cmd.session_id, true);
    let result = in_time(cmd, came, parts, holder, labels).await;
    let asks = matches!(&cmd.action, Some(command::Action::Prompt(p)) if p.queue);
    // The hub finds the place itself for whoever asks it.
    if labels.is_some() && !asks && !result.queued.is_empty() {
        let until = Instant::now() + TURN_COMES;
        let mut runs = heard.turn_after(&cmd.session_id, &over.turn);
        while runs.is_none() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
            runs = heard.turn_after(&cmd.session_id, &over.turn);
        }
        asked.moves(&cmd.id, runs.map_or(over.clone(), |turn| Cursor { turn, ..over }));
    }
    result
}

/// Carries out a command that came at `came`, giving it up when its time is over.
async fn in_time(
    cmd: &Command,
    came: Instant,
    parts: &Parts,
    holder: Option<&Path>,
    labels: Option<&Labels>,
) -> CommandResult {
    // The hub has said that it failed, or is about to, and the person may have sent it again.
    if came.elapsed() >= COMMAND_WAIT {
        return failed(
            cmd,
            Refusal::later("the session's commands before it took too long, so the node did not start it"),
        );
    }
    use command::Action::*;
    let until = (came + COMMAND_WAIT).min(Instant::now() + COMMAND_TAKES);
    let doing = act(cmd, parts, holder, until, labels);
    match cmd.action {
        // Not dropped half way through starting a process. Nothing they wait for is outside the
        // node but the hub's copy of a transcript.
        Some(Spawn(_) | Resume(_) | Fork(_)) => doing.await,
        // Several steps that belong together: the keys of an answer, a switch and the record of
        // it, an interrupt or a prompt taken off the queue and its delivery. They wait for the
        // session's own wrapper or process, and for each no longer than it may take to accept them;
        // for a turn, before the first, until `until`.
        Some(AnswerQuestion(_) | SetModel(_) | SwitchAccount(_) | Interrupt(_) | Unqueue(_)) => doing.await,
        _ => tokio::time::timeout_at(until, doing).await.unwrap_or_else(|_| {
            failed(cmd, Refusal::unsure("what it waited for on the machine did not answer, so the node gave it up"))
        }),
    }
}

fn failed(cmd: &Command, why: Refusal) -> CommandResult {
    tracing::warn!(id = %cmd.id, session = %cmd.session_id, "a command failed: {why}");
    why.on(CommandResult { command_id: cmd.id.clone(), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::Outbox;
    use saarthi_proto::control::v2::failure::Why;
    use saarthi_proto::node::v2::{Prompt, SetKeepAwake, SetModel};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    /// Held by a test that switches a model: switches take turns in the whole process.
    static SWITCHES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// A node's parts with nothing outside them, what they send dropped.
    fn parts(dir: &Path) -> Arc<Parts> {
        let (outbox, mut rx) = Outbox::new(8);
        tokio::spawn(async move { while rx.recv().await.is_some() {} });
        parts_to(dir, outbox)
    }

    fn parts_to(dir: &Path, outbox: Outbox) -> Arc<Parts> {
        let sessions = Arc::new(crate::sessions::Sessions::new(dir.into(), outbox.clone(), COMMAND_WAIT, vec![]));
        let pending = crate::pending::Pending::new(outbox.clone());
        let spawner = crate::spawner::Spawner::new(
            "no claude here".into(),
            "/bin/sh".into(),
            &[],
            None,
            Default::default(),
            sessions.clone(),
            None,
        );
        Arc::new(Parts {
            wrappers: crate::wrapper::Wrappers::new(sessions.clone(), pending.clone(), None),
            spawner,
            keep_awake: Default::default(),
            services: Default::default(),
            queue: crate::queue::Queue::new(sessions.clone()),
            uploads: dir.into(),
            sessions,
            pending,
        })
    }

    fn record(pid: u32, id: &str, status: &str) -> crate::registry::Record {
        crate::registry::Record {
            pid,
            session_id: id.into(),
            cwd: "/w".into(),
            started_at: 1,
            status: status.into(),
            messaging_socket_path: String::new(),
            claude_dir: None,
            profile: String::new(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_the_hub_has_given_up_on_is_not_started() {
        let dir = tempfile::tempdir().unwrap();
        let parts = parts(dir.path());
        let cmd =
            Command { action: Some(command::Action::SetKeepAwake(SetKeepAwake { on: true })), ..Default::default() };
        let on = || parts.keep_awake.load(std::sync::atomic::Ordering::Relaxed);
        let came = Instant::now();
        tokio::time::advance(COMMAND_WAIT).await;
        let r = in_time(&cmd, came, &parts, None, None).await;
        assert!(!r.ok && r.error.contains("did not start it"), "{r:?}");
        assert!(!on());
        assert!(in_time(&cmd, Instant::now(), &parts, None, None).await.ok);
        assert!(on());
    }

    /// A model switch at a wrapper that stands still for longer than a command may take is typed
    /// whole once it moves, and the person's own default model is put back after it.
    #[tokio::test]
    async fn a_model_switch_is_not_cut_half_way() {
        let _alone = SWITCHES.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        const BEFORE: &str = r#"{"model": "opus", "theme": "dark"}"#;
        std::fs::write(&settings, BEFORE).unwrap();
        let parts = parts(dir.path());
        let socket = dir.path().join("w/node.sock");
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let mut wrapper = tokio::net::UnixStream::connect(&socket).await.unwrap();
        wrapper.write_all(b"{\"type\":\"hello\",\"pid\":4242}\n").await.unwrap();
        parts.sessions.apply_registry(&[record(4242, "s1", "idle")]).await;
        while !parts.sessions.is_wrapped("s1").await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // It reads nothing: what goes to it piles up until no more is taken.
        let pile = || crate::wrapper::ToWrapper::Prompt { text: "x".repeat(1 << 20) };
        while tokio::time::timeout(Duration::from_millis(200), parts.wrappers.command("s1", pile())).await.is_ok() {}

        let cmd = Command {
            session_id: "s1".into(),
            action: Some(command::Action::SetModel(SetModel { model: "haiku".into(), effort: "low".into() })),
            ..Default::default()
        };
        let switch = tokio::spawn({
            let parts = parts.clone();
            async move { in_time(&cmd, Instant::now(), &parts, None, None).await }
        });
        tokio::time::sleep(COMMAND_TAKES + Duration::from_secs(1)).await;
        let mut typed = BufReader::new(wrapper).lines();
        // Claude Code saves each as the default for new sessions.
        for (command, saved) in [
            ("/model haiku", r#"{"model": "haiku", "theme": "dark"}"#),
            ("/effort low", r#"{"model": "haiku", "theme": "dark", "effortLevel": "low"}"#),
        ] {
            let typing = async { while !typed.next_line().await.unwrap().unwrap().contains(command) {} };
            tokio::time::timeout(Duration::from_secs(5), typing)
                .await
                .unwrap_or_else(|_| panic!("{command} never came"));
            std::fs::write(&settings, saved).unwrap();
        }
        assert!(switch.await.unwrap().ok);
        let back = async {
            while std::fs::read_to_string(&settings).unwrap() != BEFORE {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), back).await.expect("the default model stayed switched");
    }

    /// Whoever may read a session may ask for its commands: that keeps nothing of its person's waiting, and is asked once for all who
    /// ask meanwhile.
    #[tokio::test]
    async fn who_asks_for_the_commands_holds_up_no_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let parts = parts(dir.path());
        let socket = dir.path().join("w/node.sock");
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let (read, mut write) = tokio::net::UnixStream::connect(&socket).await.unwrap().into_split();
        let mut typed = BufReader::new(read).lines();
        write.write_all(b"{\"type\":\"hello\",\"pid\":4242,\"commands\":true}\n").await.unwrap();
        parts.sessions.apply_registry(&[record(4242, "s1", "idle")]).await;
        while !parts.sessions.is_wrapped("s1").await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let commands = Arc::new(Commands::new(parts.clone(), None, None));
        let ask = |id: String, action| {
            let commands = commands.clone();
            let cmd = Command { id, session_id: "s1".into(), action: Some(action), ..Default::default() };
            tokio::spawn(async move { commands.ask(cmd, Default::default()).await })
        };
        let lists: Vec<_> =
            (0..40).map(|n| ask(format!("l{n}"), command::Action::ListCommands(Default::default()))).collect();
        assert_eq!(typed.next_line().await.unwrap().unwrap(), r#"{"type":"commands"}"#);
        let prompt = saarthi_proto::node::v2::Prompt { text: "go on".into(), ..Default::default() };
        let prompted = ask("p".into(), command::Action::Prompt(prompt));
        let next = tokio::time::timeout(Duration::from_secs(5), typed.next_line()).await;
        assert_eq!(
            next.expect("the prompt waits for the list").unwrap().unwrap(),
            r#"{"type":"prompt","text":"go on"}"#
        );
        assert!(prompted.await.unwrap().ok);
        let said = r#"{"type":"commands","said":{"commands":[{"name":"mine","source":"user"}]}}"#;
        write.write_all(format!("{said}\n").as_bytes()).await.unwrap();
        for list in lists {
            assert_eq!(list.await.unwrap().commands[0].name, "mine");
        }
    }

    /// A wrapped session `id` whose Claude Code saves each `/model` typed to it as the default
    /// for new sessions, as the real one does. What was typed.
    async fn wrapped(parts: &Arc<Parts>, socket: &Path, pid: u32, id: &str) -> Arc<Mutex<Vec<String>>> {
        let mut wrapper = tokio::net::UnixStream::connect(socket).await.unwrap();
        wrapper.write_all(format!("{{\"type\":\"hello\",\"pid\":{pid}}}\n").as_bytes()).await.unwrap();
        parts.sessions.apply_registry(&[record(pid, id, "idle")]).await;
        while !parts.sessions.is_wrapped(id).await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let typed = Arc::new(Mutex::new(Vec::new()));
        let (settings, got) = (parts.sessions.claude_dir().join("settings.json"), typed.clone());
        tokio::spawn(async move {
            let mut lines = BufReader::new(wrapper).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some((_, model)) = line.split_once("/model ") {
                    save_model(&settings, model.split('"').next().unwrap());
                }
                got.lock().unwrap().push(line);
            }
        });
        typed
    }

    fn save_model(settings: &Path, model: &str) {
        let text = std::fs::read_to_string(settings).unwrap();
        let (head, rest) = text.split_once("\"model\": \"").unwrap();
        let (_, tail) = rest.split_once('"').unwrap();
        std::fs::write(settings, format!("{head}\"model\": \"{model}\"{tail}")).unwrap();
    }

    async fn switch(parts: &Arc<Parts>, id: &str, model: &str) -> CommandResult {
        let action = command::Action::SetModel(SetModel { model: model.into(), effort: "low".into() });
        let cmd = Command { session_id: id.into(), action: Some(action), ..Default::default() };
        in_time(&cmd, Instant::now(), parts, None, None).await
    }

    async fn until(what: &str, done: impl Fn() -> bool) {
        let wait = async {
            while !done() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(15), wait).await.unwrap_or_else(|_| panic!("never: {what}"));
    }

    /// Two sessions switched one right after the other: the second does not take the first's
    /// model for the person's own default.
    #[tokio::test]
    async fn two_model_switches_at_once_leave_the_default_as_it_was() {
        let _alone = SWITCHES.lock().await;
        const BEFORE: &str = r#"{"model": "opus", "theme": "dark"}"#;
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        std::fs::write(&settings, BEFORE).unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        wrapped(&parts, &socket, 4243, "s1").await;
        let second = wrapped(&parts, &socket, 4244, "s2").await;
        assert!(switch(&parts, "s1", "haiku").await.ok);
        let now = || std::fs::read_to_string(&settings).unwrap();
        until("the first saved its model", || now().contains("haiku")).await;
        assert!(switch(&parts, "s2", "sonnet").await.ok);
        until("the second was typed whole", || second.lock().unwrap().iter().any(|l| l.contains("/effort"))).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(now(), BEFORE);
    }

    /// A default the person sets while a switch is typed is theirs, and stays.
    #[tokio::test]
    async fn a_default_set_during_a_model_switch_stays() {
        let _alone = SWITCHES.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        std::fs::write(&settings, r#"{"model": "opus"}"#).unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let typed = wrapped(&parts, &socket, 4245, "s1").await;
        assert!(switch(&parts, "s1", "haiku").await.ok);
        until("the switch was typed whole", || typed.lock().unwrap().iter().any(|l| l.contains("/effort"))).await;
        save_model(&settings, "sonnet");
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), r#"{"model": "sonnet"}"#);
    }

    /// A session at a dialog is at work: a prompt to be queued is, and nothing is typed there.
    #[tokio::test]
    async fn a_prompt_is_queued_while_its_session_is_at_a_dialog() {
        let dir = tempfile::tempdir().unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let typed = wrapped(&parts, &socket, 4246, "s1").await;
        parts.sessions.apply_registry(&[record(4246, "s1", "waiting")]).await;
        let r = carry_out(&parts, prompt("and then this", true)).await;
        assert!(r.ok && !r.queued.is_empty(), "{r:?}");
        // One that would be keys there is refused at once, and not when its turn comes.
        let r = carry_out(&parts, prompt("abc\x15/plan", true)).await;
        assert!(!r.ok && r.error.contains("control character"), "{r:?}");
        let keys = Some("\x1b[Z".to_string());
        let interrupt = command::Action::Interrupt(saarthi_proto::node::v2::Interrupt { then_prompt: keys });
        assert!(!carry_out(&parts, interrupt).await.ok);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(typed.lock().unwrap().is_empty());
    }

    /// What claude's registry says now of session `s1`, process `pid`: later than the node's last
    /// look at it.
    fn registry_says(dir: &Path, pid: u32, status: &str, waiting_for: &str) {
        std::fs::create_dir_all(dir.join("sessions")).unwrap();
        let entry = serde_json::json!({"pid": pid, "sessionId": "s1", "cwd": "/w", "status": status,
            "waitingFor": waiting_for});
        std::fs::write(dir.join(format!("sessions/{pid}.json")), entry.to_string()).unwrap();
    }

    async fn carry_out(parts: &Arc<Parts>, action: command::Action) -> CommandResult {
        let cmd = Command { session_id: "s1".into(), action: Some(action), ..Default::default() };
        in_time(&cmd, Instant::now(), parts, None, None).await
    }

    fn prompt(text: &str, queue: bool) -> command::Action {
        command::Action::Prompt(Prompt { text: text.into(), queue, ..Default::default() })
    }

    /// The keys of a prompt, a mode or a model are an answer to a dialog: nothing is typed at one
    /// but what is meant for it, though the node last saw the session idle.
    #[tokio::test]
    async fn nothing_but_an_answer_is_typed_at_a_dialog() {
        let _alone = SWITCHES.lock().await;
        use saarthi_proto::node::v2::{Interrupt, SetPermissionMode, Unqueue};
        let dir = tempfile::tempdir().unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        std::fs::write(dir.path().join("settings.json"), "{}").unwrap();
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let typed = wrapped(&parts, &socket, 4247, "s1").await;
        parts.sessions.set_permission_mode("s1", "default").await;
        registry_says(dir.path(), 4247, "waiting", "input needed");
        for action in [
            prompt("1", false),
            command::Action::SetPermissionMode(SetPermissionMode { mode: "plan".into() }),
            command::Action::SetModel(SetModel { model: "haiku".into(), effort: String::new() }),
        ] {
            let r = carry_out(&parts, action).await;
            assert!(!r.ok && r.error.contains("waiting at a dialog"), "{r:?}");
            let waiting =
                saarthi_proto::control::v2::WrongState { is: saarthi_proto::control::v2::State::Waiting.into() };
            let why = r.failure.unwrap().why;
            assert_eq!(why, Some(saarthi_proto::control::v2::failure::Why::State(waiting)));
        }
        // Queued, it waits for the dialog to go; sent from the queue all the same, it stays there.
        let r = carry_out(&parts, prompt("later", true)).await;
        assert!(r.ok && !r.queued.is_empty(), "{r:?}");
        let queued = parts.queue.first("s1").await.unwrap();
        let r = carry_out(&parts, command::Action::Unqueue(Unqueue { queued_id: queued, send: true })).await;
        assert!(!r.ok && r.error.contains("waiting at a dialog"), "{r:?}");
        crate::link::run_queue(&parts);
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(typed.lock().unwrap().is_empty(), "{typed:?}");
        // An interrupt refuses the dialog, so what follows it is no answer.
        let interrupt = command::Action::Interrupt(Interrupt { then_prompt: Some("instead".into()) });
        assert!(carry_out(&parts, interrupt).await.ok);
        until("the interrupt was typed", || typed.lock().unwrap().iter().any(|l| l.contains("instead"))).await;

        // The node's scans see it work, and then idle.
        parts.sessions.apply_registry(&[record(4247, "s1", "busy")]).await;
        registry_says(dir.path(), 4247, "idle", "");
        parts.sessions.apply_registry(&[record(4247, "s1", "idle")]).await;
        until("the queued prompt went", || typed.lock().unwrap().iter().any(|l| l.contains("later"))).await;
        assert!(carry_out(&parts, prompt("now", false)).await.ok);
    }

    /// A request the node holds is a dialog that is about to open, whatever the registry says.
    #[tokio::test]
    async fn nothing_is_typed_while_a_request_is_held() {
        let dir = tempfile::tempdir().unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let typed = wrapped(&parts, &socket, 4248, "s1").await;
        registry_says(dir.path(), 4248, "busy", "");
        let pending = parts.pending.clone();
        let gate = saarthi_harness::Gate {
            tool: "Bash".into(),
            input: serde_json::json!({"command": "ls"}),
            ..Default::default()
        };
        let hold = tokio::spawn(async move { pending.hold("s1", &gate, Duration::from_secs(30), true).await });
        while parts.pending.snapshot().await.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let r = carry_out(&parts, prompt("1", false)).await;
        assert!(!r.ok && r.error.contains("waiting at a dialog"), "{r:?}");
        assert!(typed.lock().unwrap().is_empty());
        // Answered, the registry may say so a moment later: a prompt right after it is not refused.
        registry_says(dir.path(), 4248, "waiting", "permission prompt");
        parts.pending.release_session("s1", saarthi_proto::event::v1::ReleaseReason::Resolved).await;
        hold.await.unwrap();
        let gone = tokio::spawn({
            let dir = dir.path().to_path_buf();
            async move {
                tokio::time::sleep(Duration::from_millis(60)).await;
                registry_says(&dir, 4248, "busy", "");
            }
        });
        let r = carry_out(&parts, prompt("next", false)).await;
        assert!(r.ok, "{r:?}");
        gone.await.unwrap();
    }

    /// A question open at session `s1`'s terminal, and claude there: the first key answers it, its
    /// result is in the transcript a moment later, and a permission dialog opens, as after two calls
    /// made at once. What was typed at the question, and what at the permission dialog.
    async fn at_a_question(parts: &Arc<Parts>, dir: &Path, pid: u32) -> Arc<Mutex<(Vec<String>, Vec<String>)>> {
        let transcript = dir.join("t.jsonl");
        let ask = serde_json::json!({"type": "assistant", "uuid": "a1", "message": {"content": [{"type": "tool_use", "id": "q1",
            "name": "AskUserQuestion", "input": {"questions": [{"question": "Which?", "multiSelect": false,
            "options": [{"label": "a"}, {"label": "b"}]}]}}]}});
        std::fs::write(&transcript, format!("{ask}\n")).unwrap();
        let socket = dir.join("w/node.sock");
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let mut wrapper = tokio::net::UnixStream::connect(&socket).await.unwrap();
        wrapper.write_all(format!("{{\"type\":\"hello\",\"pid\":{pid}}}\n").as_bytes()).await.unwrap();
        let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "PreToolUse", "cwd": "/w",
            "transcript_path": transcript.to_string_lossy()});
        parts.sessions.apply_hook(&hook).await;
        parts.sessions.apply_registry(&[record(pid, "s1", "waiting")]).await;
        while !parts.sessions.is_wrapped("s1").await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        registry_says(dir, pid, "waiting", "input needed");
        let typed = Arc::new(Mutex::new((Vec::new(), Vec::new())));
        let (got, dir) = (typed.clone(), dir.to_path_buf());
        tokio::spawn(async move {
            let mut lines = BufReader::new(wrapper).lines();
            let mut answered = false;
            while let Ok(Some(line)) = lines.next_line().await {
                if answered {
                    got.lock().unwrap().1.push(line);
                    continue;
                }
                answered = true;
                got.lock().unwrap().0.push(line);
                registry_says(&dir, pid, "waiting", "permission prompt");
                tokio::time::sleep(Duration::from_millis(120)).await;
                let result = serde_json::json!({"type": "user", "uuid": "r1", "message": {"content": [{"type": "tool_result",
                    "tool_use_id": "q1", "content": "a"}]}});
                std::fs::write(&transcript, format!("{ask}\n{result}\n")).unwrap();
            }
        });
        typed
    }

    fn answer(pick: &str) -> command::Action {
        let values = saarthi_proto::event::v1::AnswerValue { values: vec![pick.into()] };
        let answers = saarthi_proto::event::v1::Answers { answers: [("Which?".to_string(), values)].into() };
        command::Action::AnswerQuestion(saarthi_proto::node::v2::AnswerQuestion { answers: Some(answers) })
    }

    /// Sent twice, an answer is typed once, and only at its question: a permission dialog that opens
    /// next would take a `1` as leave for its call.
    #[tokio::test]
    async fn an_answer_is_typed_once_and_only_at_its_question() {
        let dir = tempfile::tempdir().unwrap();
        let parts = parts(dir.path());
        let typed = at_a_question(&parts, dir.path(), 4249).await;
        let (first, second) = tokio::join!(carry_out(&parts, answer("a")), carry_out(&parts, answer("a")));
        assert!(first.ok, "{first:?}");
        assert!(!second.ok, "{second:?}");
        tokio::time::sleep(Duration::from_secs(1)).await;
        let typed = typed.lock().unwrap();
        assert_eq!((typed.0.len(), typed.1.len()), (1, 0), "{typed:?}");
    }

    /// While its question stays open, an answer is typed whole, key after key as the terminal takes them.
    #[tokio::test]
    async fn an_answer_of_several_keys_is_typed_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let typed = wrapped(&parts, &socket, 4251, "s1").await;
        let transcript = dir.path().join("t.jsonl");
        let ask = serde_json::json!({"type": "assistant", "uuid": "a1", "message": {"content": [{"type": "tool_use", "id": "q1",
            "name": "AskUserQuestion", "input": {"questions": [{"question": "Which?", "multiSelect": true,
            "options": [{"label": "a"}, {"label": "b"}]}]}}]}});
        std::fs::write(&transcript, format!("{ask}\n")).unwrap();
        let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "PreToolUse", "cwd": "/w",
            "transcript_path": transcript.to_string_lossy()});
        parts.sessions.apply_hook(&hook).await;
        registry_says(dir.path(), 4251, "waiting", "input needed");
        let r = carry_out(&parts, answer("b")).await;
        assert!(r.ok, "{r:?}");
        until("three keys", || typed.lock().unwrap().len() == 3).await;
    }

    /// Nor at another dialog that waits while the question's result is not in the transcript yet.
    #[tokio::test]
    async fn an_answer_is_not_typed_at_a_permission_dialog() {
        let dir = tempfile::tempdir().unwrap();
        let parts = parts(dir.path());
        let typed = at_a_question(&parts, dir.path(), 4250).await;
        registry_says(dir.path(), 4250, "waiting", "permission prompt");
        let r = carry_out(&parts, answer("a")).await;
        assert!(!r.ok, "{r:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(typed.lock().unwrap().0.is_empty());
    }

    /// What a command of `s1` came to, taken as from the hub, beside those before it.
    async fn takes(commands: &Commands, id: &str, action: command::Action) {
        commands.take(Command { id: id.into(), session_id: "s1".into(), action: Some(action), ..Default::default() });
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    /// Asked twice by one id a prompt is typed once and answered twice, and by the time it is answered the
    /// session has been said to work. One that a node before this one was asked for is not done.
    #[tokio::test]
    async fn a_prompt_asked_again_by_its_id_goes_once() {
        use saarthi_proto::event::v1::SessionStatus;
        use saarthi_proto::node::v2::node_message::Body;
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(1000);
        let (parts, socket) = (parts_to(dir.path(), outbox), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let typed = wrapped(&parts, &socket, 4270, "s1").await;
        registry_says(dir.path(), 4270, "idle", "");
        let commands = Commands::new(parts.clone(), None, None);
        let ask = |text: &str, id: &str, again| {
            let action = Some(prompt(text, false));
            commands.take(Command { id: id.into(), session_id: "s1".into(), action, again, ..Default::default() });
        };
        let (mut status, mut answers) = (SessionStatus::Unspecified, Vec::new());
        ask("go on", "c1", false);
        while answers.len() < 3 {
            match tokio::time::timeout(Duration::from_secs(15), rx.recv()).await.expect("unanswered").unwrap().body {
                Some(Body::Session(s)) => status = s.status(),
                Some(Body::CommandResult(r)) => {
                    assert_eq!(status, SessionStatus::Busy, "{r:?}");
                    answers.push(r);
                    match answers.len() {
                        1 => ask("go on", "c1", true),
                        2 => ask("and on", "c2", true),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        assert!(answers[0].ok && answers[0] == answers[1], "{answers:?}");
        let failure = answers[2].failure.clone().unwrap().why;
        assert!(!answers[2].ok && matches!(failure, Some(Why::Unsure(_))), "{answers:?}");
        assert_eq!(typed.lock().unwrap().iter().filter(|l| l.contains("on")).count(), 1);
        // Its registry has it idle, as a command of claude's own leaves it: that is believed in a while.
        tokio::time::sleep(Duration::from_secs(4)).await;
        parts.sessions.apply_registry(&[record(4270, "s1", "idle")]).await;
        assert_eq!(parts.sessions.idle("s1").await, Some(true));
    }

    /// What this node does not do at all it says so of, and not only in words.
    #[tokio::test]
    async fn a_node_without_a_terminal_has_no_shells_to_list_or_end() {
        use saarthi_proto::control::v2::Unsupported;
        use saarthi_proto::node::v2::{KillShell, ListShells};
        let dir = tempfile::tempdir().unwrap();
        let parts = parts(dir.path());
        let kill = command::Action::KillShell(KillShell { shell_id: "x".into() });
        for action in [command::Action::ListShells(ListShells {}), kill] {
            let r = carry_out(&parts, action).await;
            let why = r.failure.and_then(|f| f.why);
            assert_eq!(why, Some(Why::Unsupported(Unsupported { what: "terminal".into() })), "{}", r.error);
        }
    }

    /// What was refused was not done: asked again by its id once it can be, it is.
    #[tokio::test]
    async fn a_prompt_refused_at_a_dialog_goes_when_it_is_asked_again() {
        use saarthi_proto::node::v2::node_message::Body;
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(1000);
        let (parts, socket) = (parts_to(dir.path(), outbox), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let typed = wrapped(&parts, &socket, 4271, "s1").await;
        let commands = Commands::new(parts.clone(), None, None);
        for (status, ok, again) in [("waiting", false, false), ("idle", true, true), ("idle", true, true)] {
            registry_says(dir.path(), 4271, status, if ok { "" } else { "input needed" });
            let action = Some(prompt("go on", false));
            commands.take(Command { id: "c1".into(), session_id: "s1".into(), action, again, ..Default::default() });
            let r = loop {
                let said = tokio::time::timeout(Duration::from_secs(15), rx.recv()).await.expect("unanswered");
                if let Some(Body::CommandResult(r)) = said.unwrap().body {
                    break r;
                }
            };
            assert_eq!(r.ok, ok, "{r:?}");
        }
        assert_eq!(typed.lock().unwrap().iter().filter(|l| l.contains("go on")).count(), 1);
    }

    /// At a terminal that takes nothing a session is killed all the same, and nothing asked of it
    /// waits for good.
    #[tokio::test]
    async fn a_session_whose_terminal_takes_nothing_is_killed() {
        use saarthi_proto::event::v2::{Reason, fact};
        use saarthi_proto::node::v2::{Interrupt, Kill, node_message::Body};
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = Outbox::new(1000);
        let parts = parts_to(dir.path(), outbox);
        let socket = dir.path().join("w/node.sock");
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let mut program = tokio::process::Command::new("sleep").arg("60").kill_on_drop(true).spawn().unwrap();
        let pid = program.id().unwrap();
        let mut wrapper = tokio::net::UnixStream::connect(&socket).await.unwrap();
        wrapper.write_all(format!("{{\"type\":\"hello\",\"pid\":{pid}}}\n").as_bytes()).await.unwrap();
        // A turn is open, as a prompt's hook says.
        let hook = serde_json::json!({"session_id": "s1", "hook_event_name": "UserPromptSubmit", "cwd": "/w",
            "prompt": "go", "prompt_id": "p1", "transcript_path": dir.path().join("t.jsonl")});
        parts.sessions.apply_hook(&hook).await;
        parts.sessions.apply_registry(&[record(pid, "s1", "busy")]).await;
        while !parts.sessions.is_wrapped("s1").await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let commands = Commands::new(parts.clone(), None, None);
        // The first is more than the socket holds, and the wrapper reads none of it.
        takes(&commands, "prompt", prompt(&"x".repeat(4 << 20), false)).await;
        for n in 0..12 {
            let interrupt = command::Action::Interrupt(Interrupt { then_prompt: None });
            takes(&commands, &format!("interrupt {n}"), interrupt).await;
        }
        takes(&commands, "kill", command::Action::Kill(Kill {})).await;
        let ended = tokio::time::timeout(Duration::from_secs(8), program.wait()).await;
        ended.expect("the program lives").unwrap();
        drop(wrapper);
        parts.sessions.apply_registry(&[]).await;
        let (mut left, mut turns) = (14, Vec::new());
        let mut hear = async |within| {
            let said = tokio::time::timeout(within, rx.recv()).await.ok()??;
            match said.body? {
                Body::CommandResult(r) => {
                    left -= 1;
                    assert!(r.command_id != "kill" || r.ok, "{r:?}");
                }
                Body::Event(e) => {
                    for f in e.event.unwrap_or_default().facts {
                        if let Some(fact::Body::Turn(t)) = f.body {
                            turns.extend(t.ended.map(|e| (t.id, e.reason())));
                        }
                    }
                }
                _ => {}
            }
            Some(left)
        };
        while hear(Duration::from_secs(15)).await.expect("unanswered") > 0 {}
        // Once, whatever else was asked of it: the kill, the interrupts and its end each say one.
        while hear(Duration::from_secs(3)).await.is_some() {}
        assert_eq!(turns, [("p1".to_string(), Reason::Killed)]);
    }

    /// A switch behind an interrupt with a prompt: the wrapper takes four seconds over that before it
    /// comes to the switch, and the person's default is put back after Claude Code has saved.
    #[tokio::test]
    async fn a_switch_behind_an_interrupt_leaves_the_default_as_it_was() {
        let _alone = SWITCHES.lock().await;
        const BEFORE: &str = r#"{"model": "opus"}"#;
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        std::fs::write(&settings, BEFORE).unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let mut wrapper = tokio::net::UnixStream::connect(&socket).await.unwrap();
        wrapper.write_all(b"{\"type\":\"hello\",\"pid\":4252}\n").await.unwrap();
        parts.sessions.apply_registry(&[record(4252, "s1", "idle")]).await;
        while !parts.sessions.is_wrapped("s1").await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let saved = Arc::new(std::sync::atomic::AtomicBool::new(false));
        tokio::spawn({
            let (settings, saved) = (settings.clone(), saved.clone());
            async move {
                let mut lines = BufReader::new(wrapper).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    // As `run.rs` does it, and claude slower to save than usual.
                    let interrupt = line.contains("interrupt");
                    tokio::time::sleep(Duration::from_secs(if interrupt { 4 } else { 1 })).await;
                    if line.contains("/model haiku") {
                        let (settings, saved) = (settings.clone(), saved.clone());
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_secs(5)).await;
                            save_model(&settings, "haiku");
                            saved.store(true, std::sync::atomic::Ordering::Relaxed);
                        });
                    }
                }
            }
        });
        let interrupt = saarthi_proto::node::v2::Interrupt { then_prompt: Some("go on".into()) };
        assert!(carry_out(&parts, command::Action::Interrupt(interrupt)).await.ok);
        assert!(switch(&parts, "s1", "haiku").await.ok);
        until("claude saved the model", || saved.load(std::sync::atomic::Ordering::Relaxed)).await;
        until("the default is back", || std::fs::read_to_string(&settings).unwrap() == BEFORE).await;
    }

    /// Switches take turns over all sessions, and one whose turn does not come while the hub waits
    /// for it is refused, and never typed.
    #[tokio::test]
    async fn a_switch_that_waits_too_long_for_its_turn_is_not_made_later() {
        let _alone = SWITCHES.lock().await;
        const BEFORE: &str = r#"{"model": "opus"}"#;
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        std::fs::write(&settings, BEFORE).unwrap();
        let (parts, socket) = (parts(dir.path()), dir.path().join("w/node.sock"));
        tokio::spawn(parts.wrappers.clone().serve(crate::wrapper::Wrappers::bind(&socket).unwrap()));
        let mut switches = JoinSet::new();
        let mut typed = Vec::new();
        for n in 0..5 {
            let id = format!("s{n}");
            typed.push(wrapped(&parts, &socket, 4260 + n, &id).await);
        }
        for n in 0..5 {
            let parts = parts.clone();
            switches.spawn(async move {
                let asked = Instant::now();
                let r = switch(&parts, &format!("s{n}"), "haiku").await;
                assert!(asked.elapsed() < COMMAND_WAIT, "answered after {:?}", asked.elapsed());
                (n as usize, r)
            });
        }
        let mut refused = Vec::new();
        while let Some(done) = switches.join_next().await {
            let (n, r) = done.unwrap();
            if !r.ok {
                assert!(r.error.contains("nothing was typed"), "{r:?}");
                refused.push(n);
            }
        }
        assert!((1..5).contains(&refused.len()), "{refused:?}");
        // The last that was let in has finished by then, and those refused would have begun.
        tokio::time::sleep(Duration::from_secs(8)).await;
        for n in refused {
            assert!(typed[n].lock().unwrap().is_empty());
        }
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), BEFORE);
    }

    /// Answered through its hook, a question stands in claude's registry and is open in the transcript
    /// for a moment more: a second answer in that time is not typed.
    #[tokio::test]
    async fn an_answer_to_a_question_just_answered_through_its_hook_is_not_typed() {
        let dir = tempfile::tempdir().unwrap();
        let parts = parts(dir.path());
        let typed = at_a_question(&parts, dir.path(), 4253).await;
        let option = |label: &str| (label.to_string(), String::new());
        let question = saarthi_harness::Question {
            text: "Which?".into(),
            options: vec![option("a"), option("b")],
            ..Default::default()
        };
        let gate =
            saarthi_harness::Gate { tool: "AskUserQuestion".into(), questions: vec![question], ..Default::default() };
        let pending = parts.pending.clone();
        let hold = tokio::spawn(async move { pending.hold("s1", &gate, Duration::from_secs(30), true).await });
        while parts.pending.snapshot().await.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let first = carry_out(&parts, answer("a")).await;
        assert!(first.ok, "{first:?}");
        assert!(matches!(hold.await.unwrap(), saarthi_harness::Decision::Answers(_)));
        for _ in 0..3 {
            let again = carry_out(&parts, answer("a")).await;
            assert!(!again.ok && again.error.contains("already"), "{again:?}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(typed.lock().unwrap().0.is_empty());
    }
}
