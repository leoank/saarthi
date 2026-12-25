//! The hub link: one outbound `Link` stream, reconnected with backoff. Events stay in a
//! buffer until the hub acks them, so a hub restart or an outage loses nothing; on every
//! (re)connect the node registers with its current sessions and resends what the hub has not
//! stored. Sessions, pending requests and health are not buffered: the registration carries
//! the sessions and the requests still held, and health samples taken while disconnected are
//! dropped. Commands from the hub are acted on here, beside the stream (`commands.rs`), and
//! answered with a `CommandResult`, sent again when the link broke at about that time.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use saarthi_proto::event::v1::Event;
use saarthi_proto::node::v1::node_service_client::NodeServiceClient;
use saarthi_proto::node::v1::{
    Command, CommandResult, NodeMessage, Register, command, hub_message, node_message::Body,
};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_stream::wrappers::ReceiverStream;
use tonic::Request;
use tonic::transport::{Channel, Endpoint};

use crate::commands::Commands;
use crate::pending::Pending;
use crate::prompt;
use crate::sessions::Sessions;
use crate::spawner::Spawner;
use crate::wrapper::{ToWrapper, Wrappers};

const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// How long a command's answer is kept to be sent again on a new link: about what it takes to
/// notice that the old one is dead and to be back.
const ANSWER_KEPT: Duration = Duration::from_secs(60);

pub struct Config {
    /// The hub's node service, `http://host:port`, and how it is reached.
    pub hub: HubAddr,
    pub token: String,
    pub name: String,
    /// Unacked events kept at most; the oldest are dropped beyond it.
    pub buffer_cap: usize,
    /// Whether clients may open a shell on this node (`--terminal`, ADR-0054), and which:
    /// None for no terminal, an empty string for the owner's login shell, else that program.
    pub terminal: Option<String>,
    /// The shell holder's socket, which keeps the shells clients open (ADR-0078).
    pub shells: std::path::PathBuf,
}

/// What the hub's commands act on.
pub struct Parts {
    pub sessions: Arc<Sessions>,
    pub pending: Arc<Pending>,
    pub wrappers: Arc<Wrappers>,
    pub spawner: Arc<Spawner>,
    /// Whether the keep-awake hold may be taken (ADR-0031), switched by `SetKeepAwake`.
    pub keep_awake: Arc<AtomicBool>,
    /// The local services clients reach through the hub (ADR-0052).
    pub services: Arc<crate::services::Services>,
    /// Prompts held while their sessions work (phase PHS-20261117-f22kxe item 7).
    pub queue: Arc<crate::queue::Queue>,
    /// Where photos sent to sessions on the host are saved, one directory per session
    /// (ADR-0071): the state directory's `uploads/` (ADR-0080).
    pub uploads: std::path::PathBuf,
}

/// Runs until the outbox closes, which happens only when the node shuts down.
pub async fn run(cfg: Config, mut rx: mpsc::Receiver<NodeMessage>, parts: Parts) {
    // Sessions under the hub's tokens reach the Claude API through it (ADR-0051).
    let api = crate::claude_api::HubApi::new(cfg.hub.clone(), cfg.token.clone());
    parts.spawner.set_hub_api(api.clone());
    // The hub's commands run on tasks of their own: the link alone empties the outbox, so waiting
    // for a command there stopped the node's events, and for good when the command had something
    // to send and the outbox was full. Kept across connections, so a command taken is carried out
    // though the link drops.
    let parts = Arc::new(parts);
    let holder = cfg.terminal.is_some().then(|| cfg.shells.clone());
    let mut commands = Commands::new(parts.clone(), holder);
    let mut buffer = Buffer { events: VecDeque::new(), answers: VecDeque::new(), cap: cfg.buffer_cap, dropped: 0 };
    let mut backoff = MIN_BACKOFF;
    // Down until `stream` has registered.
    parts.pending.linked(false);
    loop {
        match stream(&cfg, &mut rx, &parts, &mut commands, &api, &mut buffer, &mut backoff).await {
            Ok(()) => return,
            Err(e) => {
                parts.pending.linked(false);
                tracing::warn!(error = %format!("{e:#}"), buffered = buffer.events.len(), "hub link down")
            }
        }
        // Keep draining the outbox while waiting, so hooks never block on a full channel.
        let wait = tokio::time::sleep(backoff);
        tokio::pin!(wait);
        loop {
            tokio::select! {
                _ = &mut wait => break,
                msg = rx.recv() => match msg {
                    Some(msg) => { buffer.keep(msg); }
                    None => return,
                },
            }
        }
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

struct Buffer {
    events: VecDeque<Event>,
    /// The answers of the last [`ANSWER_KEPT`], with when each was made: one made or on its way
    /// when the link broke would be lost, and its command told to have failed. The hub passes
    /// over one that nobody waits for.
    answers: VecDeque<(Instant, NodeMessage)>,
    cap: usize,
    dropped: u64,
}

impl Buffer {
    /// Keeps an event until it is acked, and a command's answer for a while; returns it as a
    /// message to send now. Other messages pass through unbuffered.
    fn keep(&mut self, msg: NodeMessage) -> NodeMessage {
        if let Some(Body::CommandResult(_)) = &msg.body {
            self.forget_old_answers();
            self.answers.push_back((Instant::now(), msg.clone()));
        }
        if let Some(Body::Event(e)) = &msg.body {
            if self.events.len() == self.cap {
                self.events.pop_front();
                self.dropped += 1;
                if self.dropped.is_power_of_two() {
                    tracing::warn!(dropped = self.dropped, "event buffer full, dropping the oldest");
                }
            }
            self.events.push_back(e.clone());
        }
        msg
    }

    fn forget_old_answers(&mut self) {
        while self.answers.front().is_some_and(|(made, _)| made.elapsed() > ANSWER_KEPT) {
            self.answers.pop_front();
        }
    }

    fn ack(&mut self, seq: u64) {
        while self.events.front().is_some_and(|e| e.seq <= seq) {
            self.events.pop_front();
        }
    }
}

/// The hub a node reports to and how it is reached, the transport boundary (ADR-0004): plain
/// TCP over the host's network, or a tailnet identity of the node's own (ADR-0048). Each node
/// holds its own, so two nodes in one process may reach their hubs differently
/// (EXP-20261126-f3e5v3). Clones share the identity once it has joined.
#[derive(Clone)]
pub struct HubAddr {
    url: String,
    /// `Some` when the hub is reached through a tailnet; the identity is there while it is on it.
    #[cfg(feature = "tailnet")]
    tailnet: Option<Arc<std::sync::RwLock<Option<Arc<saarthi_tailnet::Tailnet>>>>>,
}

impl HubAddr {
    /// The hub at `url`, `http://host:port`, over the host's network.
    pub fn direct(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            #[cfg(feature = "tailnet")]
            tailnet: None,
        }
    }

    /// The hub at `url` as named on the node's tailnet; until [`HubAddr::tailnet_up`] hands
    /// the identity over, connecting fails and the link retries.
    #[cfg(feature = "tailnet")]
    pub fn via_tailnet(url: impl Into<String>) -> Self {
        Self { url: url.into(), tailnet: Some(Default::default()) }
    }

    /// The node's tailnet identity has joined; ignored for a hub reached directly.
    #[cfg(feature = "tailnet")]
    pub fn tailnet_up(&self, tailnet: Arc<saarthi_tailnet::Tailnet>) {
        if let Some(slot) = &self.tailnet {
            *slot.write().unwrap() = Some(tailnet);
        }
    }

    /// The node's tailnet identity has left: until another is up, connecting fails.
    #[cfg(feature = "tailnet")]
    pub fn tailnet_down(&self) {
        if let Some(slot) = &self.tailnet {
            *slot.write().unwrap() = None;
        }
    }

    /// Whether the hub is reached through a tailnet identity of the node's own.
    #[cfg(feature = "tailnet")]
    pub fn is_via_tailnet(&self) -> bool {
        self.tailnet.is_some()
    }

    /// A connection to the hub. Over a tailnet, the hub's name may not resolve for a moment
    /// after a start ([[EXP-20261112-rq8kgc]]) and the caller's retry covers it.
    pub(crate) async fn dial(&self) -> Result<Channel> {
        let hub = &self.url;
        // A machine that sleeps leaves a dead link behind; HTTP/2 pings notice within half a
        // minute so the stream ends and the outbox's buffer is resent on the next connection,
        // and a connect attempt gives up in seconds (phase 1.5 item 15).
        let endpoint = Endpoint::from_shared(hub.to_string())
            .context("hub address")?
            .connect_timeout(std::time::Duration::from_secs(6))
            .tcp_keepalive(Some(std::time::Duration::from_secs(30)))
            .http2_keep_alive_interval(std::time::Duration::from_secs(15))
            .keep_alive_timeout(std::time::Duration::from_secs(10))
            .keep_alive_while_idle(true);
        #[cfg(feature = "tailnet")]
        if let Some(slot) = &self.tailnet {
            let tailnet = slot.read().unwrap().clone();
            let Some(tailnet) = tailnet else {
                bail!("not on the tailnet yet");
            };
            return endpoint
                .connect_with_connector(tailnet.connector())
                .await
                .with_context(|| format!("connecting to {hub} over tailnet {}", tailnet.name()));
        }
        endpoint.connect().await.with_context(|| format!("connecting to {hub}"))
    }
}

impl From<String> for HubAddr {
    fn from(url: String) -> Self {
        Self::direct(url)
    }
}

/// Asks the hub for the Claude token a session started at this machine's terminal runs
/// under (ADR-0046): `name`, or the node's default without one, with the account's default
/// model (ADR-0079). No token is the node's own login. The error is the hub's or the
/// network's, for the person at the terminal.
pub async fn claude_token(
    hub: &HubAddr,
    token: &str,
    name: Option<String>,
) -> Result<saarthi_proto::node::v1::ClaudeTokenReply, String> {
    let channel = hub.dial().await.map_err(|e| format!("{e:#}"))?;
    let mut client = NodeServiceClient::new(channel);
    let mut request = Request::new(saarthi_proto::node::v1::ClaudeTokenRequest { name });
    let bearer =
        format!("Bearer {token}").parse().map_err(|_| "the node token is not valid in a header".to_string())?;
    request.metadata_mut().insert("authorization", bearer);
    match client.claude_token(request).await {
        Ok(reply) => Ok(reply.into_inner()),
        Err(status) => Err(status.message().to_string()),
    }
}

/// One connection: register, resend what the hub lacks, then stream live until it breaks.
/// Ok means the outbox closed.
async fn stream(
    cfg: &Config,
    rx: &mut mpsc::Receiver<NodeMessage>,
    parts: &Parts,
    commands: &mut Commands,
    api: &Arc<crate::claude_api::HubApi>,
    buffer: &mut Buffer,
    backoff: &mut Duration,
) -> Result<()> {
    let mut client = NodeServiceClient::new(cfg.hub.dial().await?);
    let (tx, outbound) = mpsc::channel(256);
    let register = Register {
        name: cfg.name.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        sessions: parts.sessions.snapshot().await,
        pending: parts.pending.snapshot().await,
        spawn_roots: parts.spawner.roots(),
        profiles: parts.spawner.launch_profiles(),
        services: parts.services.names(),
        terminal: cfg.terminal.is_some(),
    };
    tx.send(NodeMessage { body: Some(Body::Register(register)) }).await?;
    let mut request = Request::new(ReceiverStream::new(outbound));
    let bearer = format!("Bearer {}", cfg.token).parse().context("token is not valid in a header")?;
    request.metadata_mut().insert("authorization", bearer);
    let mut inbound = client.link(request).await.context("opening the link")?.into_inner();

    let Some(hub_message::Body::Registered(registered)) = inbound.message().await?.and_then(|m| m.body) else {
        bail!("the hub did not answer the registration");
    };
    buffer.ack(registered.last_seq);
    // How far the hub has each transcript (item 20): nothing at all of this node, a new or
    // emptied hub, means every line goes again.
    let outbox = parts.sessions.outbox().clone();
    if registered.last_seq == 0 {
        outbox.forget_all();
    } else {
        outbox.acked(registered.last_seq);
    }
    let mut keep = tokio::time::interval(Duration::from_secs(3));
    tracing::info!(node_id = %registered.node_id, resending = buffer.events.len(), "registered with the hub");
    *backoff = MIN_BACKOFF;
    parts.pending.linked(true);

    // What is to go to the hub, in order: the buffer's events first, then whatever the
    // outbox brings. It is sent while the hub's acks are read: a node that resent a large
    // buffer before reading any let the acks pile up until the link broke, every time.
    let mut queue: VecDeque<NodeMessage> =
        buffer.events.iter().map(|e| NodeMessage { body: Some(Body::Event(e.clone())) }).collect();
    // Everything but events goes ahead of them: a command's answer, a session's state, a
    // request waiting on the person. Behind a backlog of transcript lines (55,850 after an
    // upgrade) an account switch's answer came after the hub had stopped waiting for it.
    buffer.forget_old_answers();
    let mut urgent: VecDeque<NodeMessage> = buffer.answers.iter().map(|(_, msg)| msg.clone()).collect();
    loop {
        tokio::select! {
            permit = tx.reserve(), if !urgent.is_empty() || !queue.is_empty() => {
                let permit = permit.map_err(|_| anyhow!("the link closed"))?;
                let next = urgent.pop_front().or_else(|| queue.pop_front()).expect("not empty");
                permit.send(next);
            }
            msg = rx.recv() => {
                let Some(msg) = msg else {
                    outbox.save();
                    return Ok(());
                };
                let msg = buffer.keep(msg);
                if matches!(msg.body, Some(Body::Event(_))) {
                    queue.push_back(msg);
                } else {
                    urgent.push_back(msg);
                }
            }
            _ = keep.tick() => outbox.save(),
            reply = inbound.message() => match reply?.and_then(|m| m.body) {
                Some(hub_message::Body::Ack(ack)) => {
                    buffer.ack(ack.seq);
                    outbox.acked(ack.seq);
                }
                // A usage probe takes a model turn: it runs on a task of its own, so the
                // commands behind it do not wait for it.
                Some(hub_message::Body::Command(cmd)) if matches!(cmd.action, Some(command::Action::Probe(_))) => {
                    let (spawner, sessions) = (parts.spawner.clone(), parts.sessions.clone());
                    tokio::spawn(async move {
                        let Some(command::Action::Probe(p)) = &cmd.action else { return };
                        let outcome = spawner.probe(p.claude_token.as_ref()).await;
                        if let Err(e) = &outcome {
                            tracing::info!(id = %cmd.id, error = %e, "usage probe failed");
                        }
                        let (ok, probe_json, error) = match outcome {
                            Ok(json) => (true, json, String::new()),
                            Err(e) => (false, String::new(), e),
                        };
                        sessions
                            .command_result(CommandResult {
                                command_id: cmd.id.clone(),
                                ok,
                                error,
                                note: String::new(),
                                probe_json,
                                gone: false,
                                queued: false,
                                session_id: String::new(),
                                shells: Vec::new(),
                                output: String::new(),
                                truncated: false,
                                memory: Vec::new(),
                                last_line_id: String::new(),
                            })
                            .await;
                    });
                }
                Some(hub_message::Body::Command(cmd)) => commands.take(cmd),
                // A client's request to a local service: answered over a stream of its own,
                // so the link keeps flowing (ADR-0052).
                Some(hub_message::Body::OpenService(open)) => {
                    tokio::spawn(crate::services::open(parts.services.clone(), api.clone(), open));
                }
                // A client's shell, on a stream of its own (ADR-0054).
                Some(hub_message::Body::OpenTerminal(open)) => {
                    tokio::spawn(crate::terminal::open(api.clone(), open, cfg.terminal.clone(), cfg.shells.clone()));
                }
                // A client's command, as `ssh host command` runs one (ADR-0084).
                Some(hub_message::Body::OpenExec(open)) => {
                    tokio::spawn(crate::exec::open(api.clone(), open, cfg.terminal.is_some()));
                }
                Some(hub_message::Body::Registered(_)) => bail!("registered twice on one stream"),
                None => bail!("the hub closed the link"),
            },
        }
    }
}

/// Carries out one command from the hub. Ok carries a note for the person, if any. `holder`
/// is the shell holder's socket when the node offers a terminal (ADR-0078).
/// What waits before it begins, and is not cut once it has, begins by `by` or not at all.
pub(crate) async fn act(cmd: &Command, parts: &Parts, holder: Option<&std::path::Path>, by: Instant) -> CommandResult {
    let mut gone = false;
    let mut shells = Vec::new();
    let mut queued = false;
    let mut forked = String::new();
    let mut output = (String::new(), false);
    let mut memory = Vec::new();
    let mut last_line_id = String::new();
    let Parts { sessions, pending, wrappers, spawner, keep_awake, queue, .. } = parts;
    let id = &cmd.session_id;
    let outcome = match &cmd.action {
        Some(command::Action::Resolve(r)) => pending.resolve(r).await.map(|()| String::new()),
        // A question the node still holds is answered through its hook; one whose hold ended
        // waits in Claude Code's dialog, answered by keys at a wrapped terminal (item 27).
        Some(command::Action::AnswerQuestion(a)) => answer_question(sessions, pending, wrappers, id, a).await,
        Some(command::Action::Prompt(p)) => match with_photos(sessions, spawner, &parts.uploads, id, p).await {
            Err(e) => Err(e),
            Ok(text) if p.queue && (sessions.busy(id).await || wrappers.dialog(id).await.is_some()) => {
                queue.push(id, &text).await;
                queued = true;
                Ok(String::new())
            }
            Ok(text) => deliver(sessions, spawner, wrappers, id, &text).await,
        },
        Some(command::Action::SetModel(m)) if !valid_model(&m.model) || !valid_effort(&m.effort) => {
            Err(format!("not a model or effort Claude Code takes: {:?} {:?}", m.model, m.effort))
        }
        Some(command::Action::SetModel(m)) if sessions.is_spawned(id).await => {
            spawner.set_model(id, &m.model, &m.effort).await.map(|()| String::new())
        }
        // Typed at the terminal, as the person would (ADR-0027, ADR-0093).
        Some(command::Action::SetModel(m)) if sessions.is_wrapped(id).await => {
            let settings = sessions.claude_dir().join("settings.json");
            type_switch(wrappers.clone(), settings, id.clone(), m.model.clone(), m.effort.clone(), by).await
        }
        Some(command::Action::SetModel(_)) => {
            Err("the session was started outside saarthi run, so its model can only be changed at its terminal".into())
        }
        Some(command::Action::ReadMemory(m)) => {
            (memory, last_line_id) = spawner.for_a_fork(id, &m.cwd).await;
            Ok(String::new())
        }
        Some(command::Action::Fork(f)) => spawner.fork(id, f).await,
        Some(command::Action::SwitchAccount(a)) if a.claude_token.is_empty() => {
            Err("name one of the hub's Claude tokens to move the session to".into())
        }
        Some(command::Action::SwitchAccount(a)) if sessions.is_spawned(id).await => {
            spawner.switch_account(id, &a.claude_token).await.map(|()| String::new())
        }
        Some(command::Action::SwitchAccount(a)) if sessions.is_wrapped(id).await => {
            wrappers.switch_account(id, &a.claude_token).await.map(|()| String::new())
        }
        Some(command::Action::SwitchAccount(_)) => Err(
            "the session was started outside saarthi, under the machine's own login, so its account cannot be switched"
                .into(),
        ),
        Some(command::Action::SetPermissionMode(m)) if !MODES.contains(&m.mode.as_str()) => {
            Err(format!("not a permission mode Claude Code takes: {:?}", m.mode))
        }
        Some(command::Action::SetPermissionMode(m)) if sessions.is_spawned(id).await => {
            spawner.set_permission_mode(id, &m.mode).await.map(|()| String::new())
        }
        // Shift+Tab at the terminal, as the person would, until the cycle reaches the mode
        // (EXP-20261209-m72qhj); the next hook says where it landed.
        Some(command::Action::SetPermissionMode(m)) if sessions.is_wrapped(id).await => {
            let now = sessions.permission_mode(id).await;
            match presses(&now, &m.mode) {
                Ok(0) => Ok(String::new()),
                Ok(times) => wrappers
                    .type_no_answer(id, ToWrapper::Keys { keys: SHIFT_TAB.into(), times })
                    .await
                    .map(|()| "switching at its terminal: its next prompt confirms the mode".into()),
                Err(e) => Err(e),
            }
        }
        Some(command::Action::SetPermissionMode(_)) => {
            Err("the session was started outside saarthi run, so its mode can only be changed at its terminal".into())
        }
        Some(command::Action::TaskOutput(t)) if !crate::tasks::valid_id(&t.task_id) => {
            Err(format!("not a background shell's id: {:?}", t.task_id))
        }
        Some(command::Action::StopTask(t)) if !crate::tasks::valid_id(&t.task_id) => {
            Err(format!("not a background shell's id: {:?}", t.task_id))
        }
        // The SDK's request for a spawned session, else the file its transcript names
        // (EXP-20261209-m72qv9).
        Some(command::Action::TaskOutput(t)) => {
            let mut got = Err("no output of that background shell is known".to_string());
            if sessions.is_spawned(id).await {
                got = spawner.task_output(id, &t.task_id).await;
            }
            if got.is_err()
                && let Some(path) = sessions.task_output_file(id, &t.task_id).await
            {
                got = crate::tasks::read_tail(&path);
            }
            got.map(|o| {
                output = o;
                String::new()
            })
        }
        Some(command::Action::StopTask(t)) if sessions.is_spawned(id).await => {
            spawner.stop_task(id, &t.task_id).await.map(|()| String::new())
        }
        // No request stops one at a terminal: Claude is asked to, with its TaskStop tool.
        Some(command::Action::StopTask(t)) => {
            let text = format!("Stop the background shell {} with TaskStop, and do nothing else.", t.task_id);
            deliver(sessions, spawner, wrappers, id, &text).await.map(|note| {
                if note.is_empty() { "asked Claude to stop it: its next turn does".to_string() } else { note }
            })
        }
        Some(command::Action::Unqueue(u)) => match queue.take(id, &u.queued_id).await {
            Some(q) if u.send => {
                let sent = tokio::time::timeout_at(by, deliver(sessions, spawner, wrappers, id, &q.text)).await;
                let sent = sent.unwrap_or_else(|_| Err("it could not be sent in time, and is still queued".into()));
                if sent.is_err() {
                    queue.unshift(id, q).await;
                }
                sent
            }
            Some(_) => Ok(String::new()),
            None => Ok("it was no longer queued".into()),
        },
        Some(command::Action::Interrupt(i)) if sessions.is_spawned(id).await => {
            spawner.interrupt(id, i.then_prompt.as_deref()).await.map(|()| String::new())
        }
        Some(command::Action::Interrupt(i)) => {
            let interrupt = ToWrapper::Interrupt { then_prompt: i.then_prompt.clone() };
            wrappers.command(&cmd.session_id, interrupt).await.map(|()| String::new())
        }
        Some(command::Action::Kill(_)) if sessions.is_spawned(id).await => {
            spawner.kill(id).await.map(|()| String::new())
        }
        Some(command::Action::Kill(_)) if sessions.is_wrapped(id).await => {
            wrappers.kill(id).await.map(|()| String::new())
        }
        // Nothing of it runs here: the node restarted since, or it was never this node's.
        Some(command::Action::Kill(_)) if sessions.pid(id).await.is_none() => {
            gone = true;
            Ok("it was not running on this node any more; it is marked ended".into())
        }
        Some(command::Action::Kill(_)) => terminate(sessions, id).await,
        Some(command::Action::Spawn(s)) => spawner
            .spawn(id, &s.cwd, &s.prompt, &s.model, s.create, &s.permission_mode, &s.profile, s.claude_token.as_ref())
            .await
            .map(|()| String::new()),
        Some(command::Action::Resume(r)) => spawner
            .resume(id, &r.cwd, &r.prompt, &r.model, r.claude_token.as_ref(), &r.profile, &r.last_line_id)
            .await
            .map(|fork| match fork {
                Some(fork) => {
                    let note = "this machine's copy of the session and the hub's went different ways, so the hub's \
                        resumed as a new session; this machine's copy is untouched"
                        .to_string();
                    forked = fork;
                    note
                }
                None => String::new(),
            }),
        Some(command::Action::SetKeepAwake(k)) => {
            keep_awake.store(k.on, Ordering::Relaxed);
            tracing::info!(on = k.on, "keep-awake switched from a client");
            Ok(String::new())
        }
        Some(command::Action::Probe(_)) => Err("a probe is run apart".to_string()),
        Some(command::Action::ListShells(_)) | Some(command::Action::KillShell(_)) if holder.is_none() => {
            Err("this node offers no terminal: it runs without --terminal".to_string())
        }
        // No holder answering holds no shells.
        Some(command::Action::ListShells(_)) => match crate::shells::connect(holder.unwrap()).await {
            Ok(mut c) => match c.list(saarthi_proto::shells::v1::ListRequest {}).await {
                Ok(r) => {
                    shells = r.into_inner().shells;
                    Ok(String::new())
                }
                Err(e) => Err(format!("the shell holder: {}", e.message())),
            },
            Err(_) => Ok(String::new()),
        },
        Some(command::Action::KillShell(k)) => match crate::shells::connect(holder.unwrap()).await {
            Ok(mut c) => match c.kill(saarthi_proto::shells::v1::KillRequest { id: k.shell_id.clone() }).await {
                Ok(r) if r.get_ref().killed => Ok(String::new()),
                Ok(_) => Err("no such shell: it ended or was killed".to_string()),
                Err(e) => Err(format!("the shell holder: {}", e.message())),
            },
            Err(_) => Err("no such shell: the shell holder is not running".to_string()),
        },
        None => Err("the command has no action".to_string()),
    };
    if let Err(e) = &outcome {
        tracing::info!(id = %cmd.id, session = %cmd.session_id, error = %e, "command refused");
    }
    let (ok, note, error) = match outcome {
        Ok(note) => (true, note, String::new()),
        Err(error) => (false, String::new(), error),
    };
    CommandResult {
        command_id: cmd.id.clone(),
        ok,
        error,
        note,
        probe_json: String::new(),
        gone,
        queued,
        session_id: forked,
        shells,
        output: output.0,
        truncated: output.1,
        memory,
        last_line_id,
    }
}

/// Kills a bare session: SIGTERM to the pid the registry gave.
async fn terminate(sessions: &Sessions, id: &str) -> Result<String, String> {
    let Some(pid) = sessions.pid(id).await else {
        return Err("no running process of this session is known".into());
    };
    if sessions.session_for_pid(pid).await.as_deref() != Some(id) {
        return Err("the session has ended".into());
    }
    let pid = libc::pid_t::try_from(pid).map_err(|_| "bad pid".to_string())?;
    if unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
        return Err(format!("SIGTERM to {pid}: {}", std::io::Error::last_os_error()));
    }
    Ok(format!("sent SIGTERM to pid {pid}; the session ends when Claude Code exits"))
}

/// The permission modes Claude Code takes (EXP-20261209-m72qhj).
const MODES: [&str; 5] = ["default", "acceptEdits", "plan", "auto", "bypassPermissions"];
/// What Shift+Tab cycles through at its terminal, in order; bypass is not in it unless the
/// session was started with it.
const CYCLE: [&str; 4] = ["acceptEdits", "plan", "auto", "default"];
const SHIFT_TAB: &str = "\x1b[Z";

/// How many Shift+Tab presses take a terminal session from mode `now` to `to`.
fn presses(now: &str, to: &str) -> Result<u32, String> {
    let at = |m: &str| CYCLE.iter().position(|c| *c == m);
    match (at(now), at(to)) {
        (_, None) => Err(format!("{to} cannot be reached at a terminal: start the session in it")),
        (None, _) if now.is_empty() => Err("its mode is not known yet: the node learns it at its next prompt".into()),
        (None, _) => Err(format!("from {now}, Shift+Tab does not cycle as usual: change it at its terminal")),
        (Some(a), Some(b)) => Ok(((b + CYCLE.len() - a) % CYCLE.len()) as u32),
    }
}

#[cfg(test)]
#[test]
fn shift_tab_reaches_a_mode_by_the_cycle_and_names_what_it_cannot() {
    assert_eq!(presses("acceptEdits", "plan"), Ok(1));
    assert_eq!(presses("default", "acceptEdits"), Ok(1));
    assert_eq!(presses("plan", "default"), Ok(2));
    assert_eq!(presses("auto", "auto"), Ok(0));
    assert!(presses("", "plan").is_err());
    assert!(presses("plan", "bypassPermissions").is_err());
}

/// A model as `/model` and `set_model` take it: an alias or an id; nothing to type into a
/// terminal beyond that.
/// The prompt's text, with its photos saved where the session can read them and their paths
/// added (ADR-0071).
async fn with_photos(
    sessions: &Sessions,
    spawner: &Spawner,
    uploads: &std::path::Path,
    id: &str,
    p: &saarthi_proto::node::v1::Prompt,
) -> Result<String, String> {
    if p.attachments.is_empty() {
        return Ok(p.text.clone());
    }
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("not a session id".into());
    }
    let profile = sessions.profile(id).await;
    let state = spawner.profiles().get(&profile).ok().flatten().and_then(|p| p.state_dir.clone());
    let dir = crate::uploads::dir(uploads, state.as_deref(), id);
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let (text, photos) = (p.text.clone(), p.attachments.clone());
    tokio::task::spawn_blocking(move || crate::uploads::save(&dir, &text, &photos, now))
        .await
        .map_err(|e| e.to_string())?
}

/// After a typed `/model`, the wait before the Enter that confirms Claude Code's "Switch
/// model?", and before the next command; Claude Code saves its defaults by then.
const TYPED_SWITCH_PAUSE: std::time::Duration = std::time::Duration::from_millis(1500);

/// How long after the last key Claude Code is given to have saved the model, when it was not seen to:
/// a default put back before that would be written over.
const TYPED_SWITCH_SAVED: std::time::Duration = std::time::Duration::from_secs(10);

/// Held by a switch from before it reads the user's defaults until it has put them back: one
/// begun in between would take the first's model for the user's own and leave it there.
static SWITCHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Switches a wrapped session's model and effort as a person would at its terminal
/// (EXP-20261222-e14df0, RUN-20261222-ebmn40): `/model`, an Enter after a pause, which takes
/// "Switch model?" when Claude Code asks (after a first turn) and does nothing when it does
/// not, then `/effort`. Claude Code saves both as the user's default for new sessions; the
/// defaults found before are put back, so the switch is this session's only. The first
/// command answers; the rest is typed after the answer. One switch at a time ([`SWITCHING`]), and
/// one that does not begin by `by` is not made.
pub async fn type_switch(
    wrappers: Arc<crate::wrapper::Wrappers>,
    settings: std::path::PathBuf,
    id: String,
    model: String,
    effort: String,
    by: Instant,
) -> Result<String, String> {
    let first = if model.is_empty() { format!("/effort {effort}") } else { format!("/model {model}") };
    if model.is_empty() && effort.is_empty() {
        return Ok(String::new());
    }
    let one_at_a_time = tokio::time::timeout_at(by, SWITCHING.lock()).await.map_err(
        |_| "other sessions' models are being switched, one at a time: nothing was typed, try again in a moment",
    )?;
    let mut turn = wrappers.turn_by(&id, by).await?;
    if wrappers.dialog(&id).await.is_some() {
        return Err(crate::wrapper::AT_DIALOG.into());
    }
    let mut defaults = crate::defaults::Switch::begin(settings, &model, &effort);
    wrappers.type_in(&mut turn, ToWrapper::Prompt { text: first }).await?;
    tokio::spawn(async move {
        let _one_at_a_time = one_at_a_time;
        let mut typed = Ok(());
        if !model.is_empty() {
            defaults.pause(TYPED_SWITCH_PAUSE).await;
            // Another dialog than claude's own "Switch model?" would take the Enter for its answer.
            typed = match wrappers.dialog(&id).await.as_deref() {
                None | Some("dialog open") => {
                    wrappers.type_in(&mut turn, ToWrapper::Keys { keys: "\r".into(), times: 1 }).await
                }
                Some(_) => Err(crate::wrapper::AT_DIALOG.into()),
            };
            if typed.is_ok() && !effort.is_empty() {
                defaults.pause(TYPED_SWITCH_PAUSE).await;
                typed = match wrappers.dialog(&id).await {
                    None => wrappers.type_in(&mut turn, ToWrapper::Prompt { text: format!("/effort {effort}") }).await,
                    Some(_) => Err(crate::wrapper::AT_DIALOG.into()),
                };
            }
        }
        defaults.pause(TYPED_SWITCH_PAUSE).await;
        drop(turn);
        defaults.saved(TYPED_SWITCH_SAVED).await;
        if let Err(e) = typed {
            tracing::warn!(session = %id, error = %e, "a typed model switch stopped short");
        }
        if let Err(e) = defaults.put_back() {
            tracing::warn!(session = %id, error = %e, "could not put Claude Code's defaults back after a switch");
        }
    });
    Ok(String::new())
}

fn valid_model(m: &str) -> bool {
    m.len() <= 64 && m.chars().all(|c| c.is_ascii_alphanumeric() || "-_.[]".contains(c))
}

fn valid_effort(e: &str) -> bool {
    matches!(e, "" | "low" | "medium" | "high" | "xhigh" | "max")
}

/// Starts delivering prompts queued while their sessions work, as each is next idle.
pub fn run_queue(parts: &Parts) -> tokio::task::JoinHandle<()> {
    let (sessions, spawner, wrappers) = (parts.sessions.clone(), parts.spawner.clone(), parts.wrappers.clone());
    tokio::spawn(crate::queue::run(parts.queue.clone(), move |id: String, text: String| {
        let (sessions, spawner, wrappers) = (sessions.clone(), spawner.clone(), wrappers.clone());
        async move { deliver(&sessions, &spawner, &wrappers, &id, &text).await }
    }))
}

/// Hands a prompt to a session now, the way its kind takes one; Ok carries a note.
pub async fn deliver(
    sessions: &Sessions,
    spawner: &Spawner,
    wrappers: &Wrappers,
    id: &str,
    text: &str,
) -> Result<String, String> {
    if sessions.is_spawned(id).await {
        spawner.prompt(id, text).await.map(|()| String::new())
    } else if sessions.is_wrapped(id).await {
        // Typed at the terminal, so Claude sees the person's own prompt (ADR-0027).
        wrappers.type_no_answer(id, ToWrapper::Prompt { text: text.into() }).await.map(|()| String::new())
    } else {
        prompt(sessions, id, text).await
    }
}

async fn prompt(sessions: &Sessions, session_id: &str, text: &str) -> Result<String, String> {
    let target = sessions.prompt_target(session_id).await?;
    match prompt::deliver(sessions.claude_dir(), session_id, &target, text).await? {
        prompt::Delivery::Queued => Ok("sent over the messaging socket: the session was not started \
            by saarthi run, so Claude sees it as a message from another session"
            .to_string()),
        prompt::Delivery::HeldForApproval => Ok("the session bypasses permissions, so Claude \
            Code holds the prompt until it is approved at the terminal"
            .to_string()),
    }
}

/// Answers a session's open AskUserQuestion: the node's hold on it if it has one, else by
/// typing into Claude Code's dialog through the session's wrapper (EXP-20261216-qbhtsh).
async fn answer_question(
    sessions: &Sessions,
    pending: &Pending,
    wrappers: &Wrappers,
    id: &str,
    a: &saarthi_proto::node::v1::AnswerQuestion,
) -> Result<String, String> {
    let answers = a.answers.clone().unwrap_or_default();
    let held = pending
        .snapshot()
        .await
        .into_iter()
        .find(|p| p.session_id == id && p.tool_name == crate::pending::QUESTION_TOOL);
    if let Some(p) = held {
        let r = saarthi_proto::event::v1::Resolution {
            pending_id: p.id,
            decision: Some(saarthi_proto::event::v1::resolution::Decision::Answers(answers)),
        };
        return pending.resolve(&r).await.map(|()| String::new());
    }
    if !sessions.is_wrapped(id).await {
        return Err("its question waits at its terminal: only a session under saarthi run can be answered from here once the node no longer holds it".into());
    }
    let path = sessions.transcript_path(id).await.ok_or("its transcript is not known")?;
    let open = || {
        let path = path.clone();
        async { tokio::task::spawn_blocking(move || crate::dialog::open_question(&path)).await.ok().flatten() }
    };
    let mut turn = wrappers.turn(id).await?;
    let (call, questions) = open().await.ok_or("it has no question waiting")?;
    let picks = answers.answers.into_iter().map(|(q, v)| (q, v.values)).collect();
    let keys = crate::dialog::keys(&questions, &picks)?;
    if !wrappers.asks(id).await {
        return Err("its question is not what waits at its terminal now".into());
    }
    if pending.just_answered(id) || !turn.answers(&call) {
        return Err("its question was answered from here already: if it still waits, answer it at its terminal".into());
    }
    for (n, k) in keys.into_iter().enumerate() {
        // A question by itself takes its pick at once, and the Enter that hands several in would meet
        // whatever came next.
        turn.typed().await;
        if n > 0 {
            let waits = wrappers.asks(id).await;
            if open().await.is_none_or(|(id, _)| id != call) {
                break;
            }
            if !waits {
                return Err("its question went from its terminal before the answer was typed whole".into());
            }
        }
        wrappers.type_in(&mut turn, ToWrapper::Keys { keys: k, times: 1 }).await?;
    }
    Ok("typed into its terminal's dialog".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One node set to reach its hub through a tailnet leaves another in the same process on
    /// the host's network, which a process-wide setting did not (EXP-20261126-f3e5v3).
    #[cfg(feature = "tailnet")]
    #[tokio::test]
    async fn each_node_reaches_its_hub_its_own_way() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let over_tailnet = HubAddr::via_tailnet(url.clone());
        let direct = HubAddr::direct(url);
        let e = over_tailnet.dial().await.unwrap_err();
        assert_eq!(e.to_string(), "not on the tailnet yet");
        // The direct one connects over TCP: whatever answers, it is not the tailnet's refusal.
        let accept = tokio::spawn(async move { listener.accept().await.map(|_| ()) });
        let dialled = tokio::time::timeout(Duration::from_secs(2), direct.dial()).await;
        assert!(!matches!(&dialled, Ok(Err(e)) if e.to_string().contains("tailnet")));
        accept.await.unwrap().unwrap();
    }

    fn event(seq: u64) -> NodeMessage {
        NodeMessage { body: Some(Body::Event(Event { seq, ..Default::default() })) }
    }

    #[test]
    fn buffer_drops_acked_and_oldest() {
        let mut b = Buffer { events: VecDeque::new(), answers: VecDeque::new(), cap: 3, dropped: 0 };
        for seq in 1..=4 {
            b.keep(event(seq));
        }
        assert_eq!(b.events.iter().map(|e| e.seq).collect::<Vec<_>>(), [2, 3, 4]);
        assert_eq!(b.dropped, 1);
        b.ack(3);
        assert_eq!(b.events.iter().map(|e| e.seq).collect::<Vec<_>>(), [4]);
    }
}
