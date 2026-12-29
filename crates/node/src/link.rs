//! The hub link: one outbound `Link` stream, reconnected with backoff. Events stay in a
//! buffer until the hub acks them, on disk too, so a restart of either or an outage loses nothing; on every
//! (re)connect the node registers with its current sessions and resends what the hub has not
//! stored. Sessions, pending requests and health are not buffered: the registration carries
//! the sessions and the requests still held, and health samples taken while disconnected are
//! dropped. Commands from the hub are acted on here, beside the stream (`commands.rs`), and
//! answered with a `CommandResult`, sent again when the link broke at about that time.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use saarthi_harness::{Origin, Takes, wire};
use saarthi_proto::MESSAGE_MOST;
use saarthi_proto::event::v1::PendingKind;
use saarthi_proto::event::v2::{self, RecordKind, fact::Body as Said};
use saarthi_proto::node::v2::node_service_client::NodeServiceClient;
use saarthi_proto::node::v2::{
    Arrival, Command, CommandResult, NodeMessage, ReadMemory, Register, Resume, command, hub_message,
    node_message::Body,
};
use saarthi_proto::prost::Message;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::{Channel, Endpoint};

use crate::commands::Commands;
use crate::control::{Controls, Outcome};
use crate::hub_client::HubClient;
use crate::ids::Ids;
use crate::outbox::Outbox;
use crate::pending::Pending;
use crate::refusal::Refusal;
use crate::sessions::Sessions;
use crate::spawner::{Carried, Given, Resumed, Spawner};
use crate::unacked::{self, Unacked};
use crate::wrapper::{TURN_WAIT, Wrappers};

const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// How often a machine that has joined no hub looks whether it has.
const JOINS_WITHIN: Duration = Duration::from_secs(5);

/// How many lines of transcripts are held for the hub, and how many bytes of them. The next line of a session that
/// runs waits behind them: with 64 MB some minutes at 0.85 MB a second, with this 3 seconds, and on a fast
/// link as much gets through (`spikes/29-moved-again/slow.py`).
const LINES_MOST: usize = 20_000;
const BYTES_MOST: usize = 1 << 20;

/// How long a command's answer is kept to be sent again on a new link: about what it takes to
/// notice that the old one is dead and to be back.
const ANSWER_KEPT: Duration = Duration::from_secs(60);

/// How long the hub may take to have what waited for it before it counts as here all the same.
const CATCH_UP: Duration = Duration::from_secs(30);

pub struct Config {
    pub hub: Arc<HubClient>,
    pub name: String,
    /// Unacked events kept at most; beyond it the oldest is dropped that is in no transcript.
    pub buffer_cap: usize,
    /// Where they are kept over a restart too; `None` for not at all.
    pub unacked: Option<std::path::PathBuf>,
    /// The same of what the node was asked to make and what came of it.
    pub asked: Option<std::path::PathBuf>,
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

impl Parts {
    fn controls(&self) -> Controls {
        Controls { sessions: self.sessions.clone(), spawner: self.spawner.clone(), wrappers: self.wrappers.clone() }
    }
}

/// Runs until the outbox closes, which happens only when the node shuts down.
pub async fn run(cfg: Config, rx: mpsc::Receiver<NodeMessage>, parts: Parts) {
    let parts = Arc::new(parts);
    let commands = Arc::new(commands(&cfg, &parts));
    run_by(cfg, rx, parts, commands).await
}

/// By what the hub's commands are carried out, and those of somebody at the machine.
pub(crate) fn commands(cfg: &Config, parts: &Arc<Parts>) -> Commands {
    Commands::new(parts.clone(), cfg.terminal.is_some().then(|| cfg.shells.clone()), cfg.asked.clone())
}

pub(crate) async fn run_by(
    cfg: Config,
    mut rx: mpsc::Receiver<NodeMessage>,
    parts: Arc<Parts>,
    commands: Arc<Commands>,
) {
    // The hub's commands run on tasks of their own: the link alone empties the outbox, so waiting
    // for a command there stopped the node's events, and for good when the command had something
    // to send and the outbox was full. Kept across connections, so a command taken is carried out
    // though the link drops.
    // Those of a transcript are read as they fit, so that what is full leaves none of them out.
    parts.sessions.outbox().lines_at_most(LINES_MOST.min(cfg.buffer_cap / 2), BYTES_MOST);
    let (log, unacked) = Unacked::open(cfg.unacked.as_ref());
    parts.sessions.outbox().had_acked(log.acked);
    // What this run numbers goes above what an earlier one did, whatever the clock says.
    for a in &unacked {
        if let Some(event) = &a.event {
            parts.sessions.outbox().heard().keep(event, a.record.as_ref().map(|r| r.id.as_str()));
        }
    }
    let of = unacked.iter().filter_map(|a| Some(a.event.as_ref()?.session.clone())).collect();
    let earlier = unacked.iter().map(|a| a.seq).max().unwrap_or(0).max(parts.sessions.outbox().acked_seq());
    // Without a number is what still waits for its session's lines to be sent again.
    let (events, held): (Vec<_>, Vec<_>) = unacked.into_iter().partition(|a| a.seq > 0);
    parts.sessions.outbox().hold(held.iter().cloned());
    parts.sessions.outbox().above(earlier);
    let mut buffer = Buffer {
        events: events.into(),
        held,
        log,
        answers: VecDeque::new(),
        cap: cfg.buffer_cap,
        dropped: 0,
        earlier: Some(earlier),
        of,
        outbox: parts.sessions.outbox().clone(),
    };
    let mut backoff = MIN_BACKOFF;
    // Down until `stream` has registered.
    parts.pending.linked(false);
    loop {
        // Also when the hub refused what it was before: a changed secret needs no restart.
        cfg.hub.look();
        let linked = match cfg.hub.is_known() {
            true => Some(stream(&cfg, &mut rx, &parts, &commands, &mut buffer, &mut backoff).await),
            false => None,
        };
        match linked {
            // Nobody waits longer for a machine that has just joined.
            None => backoff = JOINS_WITHIN,
            Some(Ok(())) => return,
            Some(Err(e)) => {
                parts.pending.linked(false);
                let status = e.downcast_ref::<tonic::Status>();
                let refused =
                    status.filter(|s| matches!(s.code(), tonic::Code::Unauthenticated | tonic::Code::AlreadyExists));
                cfg.hub.refuses(refused.map(|s| s.message()).unwrap_or_default());
                parts.sessions.outbox().hub_is_away(refused.is_some());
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
        backoff = if cfg.hub.is_known() { (backoff * 2).min(MAX_BACKOFF) } else { MIN_BACKOFF };
    }
}

/// A message that the hub takes: one too large for it goes without what makes it so, and says that. The hub
/// would break the link at it, and the node send it again on the next one, for ever.
fn fitting(mut msg: NodeMessage) -> NodeMessage {
    let size = msg.encoded_len();
    if size <= MESSAGE_MOST {
        return msg;
    }
    let mb = size >> 20;
    match &mut msg.body {
        Some(Body::Event(a)) => {
            let what = match a.record.take().map(|r| r.kind()) {
                Some(RecordKind::Line) => "A line of the transcript",
                Some(RecordKind::Before) => "A file as it was before an edit",
                _ => "Something that was reported",
            };
            let event = a.event.get_or_insert_default();
            tracing::error!(session = %event.session, mb, "too large for the hub, and left out there: {what}");
            // What was read from it is clipped, but for what a person or the agent said.
            if event.encoded_len() > MESSAGE_MOST / 2 {
                event.facts.clear();
            }
            event.facts.push(wire::fact(Said::Item(v2::Item {
                id: format!("left-out-{}", a.seq),
                role: v2::Role::Notice.into(),
                text: format!("{what} is {mb} MB, too large for the hub: it is on this session's machine alone."),
                ..Default::default()
            })));
        }
        Some(Body::CommandResult(r)) => {
            let (command_id, error) =
                (std::mem::take(&mut r.command_id), format!("the answer is {mb} MB, too large to send"));
            tracing::error!(id = %command_id, mb, "a command's answer is too large for the hub");
            *r = Refusal::from(error).on(CommandResult { command_id, ..Default::default() });
        }
        _ => {
            tracing::error!(mb, "a message too large for the hub is left out");
            msg.body = None;
        }
    }
    msg
}

struct Buffer {
    events: VecDeque<Arrival>,
    /// What the outbox holds until its session's lines are sent, or held since `events` was last empty: here
    /// for the log alone.
    held: Vec<Arrival>,
    log: Unacked,
    /// The answers of the last [`ANSWER_KEPT`], with when each was made: one made or on its way
    /// when the link broke would be lost, and its command told to have failed. The hub passes
    /// over one that nobody waits for.
    answers: VecDeque<(Instant, NodeMessage)>,
    cap: usize,
    dropped: u64,
    /// The sessions of which an earlier run left something unsaid.
    of: BTreeSet<String>,
    /// The highest number of an earlier run's, until the hub was first met in this one.
    earlier: Option<u64>,
    outbox: Outbox,
}

impl Buffer {
    /// Keeps an event until it is acked, and a command's answer for a while; returns it as a
    /// message to send now. Other messages pass through unbuffered.
    fn keep(&mut self, mut msg: NodeMessage) -> NodeMessage {
        if let Some(Body::Event(a)) = &mut msg.body {
            a.seq = self.outbox.number(a.seq);
        }
        let msg = fitting(msg);
        if let Some(Body::CommandResult(_)) = &msg.body {
            self.forget_old_answers();
            self.answers.push_back((Instant::now(), msg.clone()));
        }
        if let Some(Body::Event(e)) = &msg.body {
            // Never a line: the next one's acknowledgement would count for it. They are few enough.
            if self.events.len() >= self.cap
                && let Some(at) = self.events.iter().position(|a| !unacked::again(a))
            {
                self.events.remove(at);
                self.dropped += 1;
                if self.dropped.is_power_of_two() {
                    tracing::warn!(dropped = self.dropped, "event buffer full, dropping the oldest");
                }
            }
            self.events.push_back(e.clone());
            self.log.add(e, self.held.iter().chain(&self.events));
        }
        msg
    }

    fn forget_old_answers(&mut self) {
        while self.answers.front().is_some_and(|(made, _)| made.elapsed() > ANSWER_KEPT) {
            self.answers.pop_front();
        }
    }

    /// The hub has this node's events up to `last_seq`. When the first of this run's numbers is not above
    /// that, as none was sent yet, the clock went back: they are numbered anew.
    fn meet(&mut self, last_seq: u64) {
        let Some(earlier) = self.earlier.take() else { return };
        let more = self.outbox.above(last_seq);
        if more > 0 {
            tracing::warn!(last_seq, "the clock is behind what the hub has of this node: numbering goes on above that");
            self.events.iter_mut().filter(|a| a.seq > earlier).for_each(|a| a.seq += more);
            self.log.again(self.held.iter().chain(&self.events));
        }
    }

    /// The transcripts are read again from their start: their lines go, as the hub would have the last before
    /// those it lacks, and what is in no transcript waits for them.
    fn read_again(&mut self, last_seq: u64) {
        self.log.acked = last_seq;
        let held: Vec<Arrival> =
            self.events.drain(..).filter(|a| !unacked::again(a)).map(|a| Arrival { seq: 0, ..a }).collect();
        self.outbox.hold(held.iter().cloned());
        self.held.extend(held);
        // In this order on disk: killed between the two, a node goes by its marks of before, and has no late
        // lines to send first.
        self.log.again(self.held.iter());
        self.outbox.save();
    }

    fn ack(&mut self, seq: u64) {
        self.log.acked = self.log.acked.max(seq);
        while self.events.front().is_some_and(|e| e.seq <= seq) {
            self.events.pop_front();
        }
        if self.events.is_empty() && self.outbox.held().is_empty() {
            self.held.clear();
            self.log.clear();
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

/// What a hub without this node's service says, which is nothing, in words that say what to do.
pub(crate) fn of_an_old_hub(status: &tonic::Status) -> Option<&'static str> {
    (status.code() == tonic::Code::Unimplemented && status.message().is_empty()).then_some(
        "this hub is of 0.29 or before and takes no node of 0.30 or later: upgrade the hub, or run its version of \
         saarthi-node here",
    )
}

/// Why the hub does not open the link.
fn refused(status: tonic::Status) -> anyhow::Error {
    match of_an_old_hub(&status) {
        Some(why) => anyhow!(why),
        None => anyhow::Error::new(status).context("opening the link"),
    }
}

/// The home of this user, as a session in it names its directory: by no link.
fn home() -> String {
    let home = std::env::home_dir().and_then(|h| h.canonicalize().ok());
    let home = home.map(|h| h.to_string_lossy().into_owned());
    home.filter(|h| saarthi_proto::repository::is_dir(h)).unwrap_or_default()
}

/// One connection: register, resend what the hub lacks, then stream live until it breaks.
/// Ok means the outbox closed.
async fn stream(
    cfg: &Config,
    rx: &mut mpsc::Receiver<NodeMessage>,
    parts: &Parts,
    commands: &Commands,
    buffer: &mut Buffer,
    backoff: &mut Duration,
) -> Result<()> {
    let mut client = NodeServiceClient::new(cfg.hub.dial().await?);
    let (tx, outbound) = mpsc::channel(256);
    let outbox = parts.sessions.outbox().clone();
    let (mut sessions, mut pending) = (parts.sessions.snapshot().await, parts.pending.snapshot().await);
    sessions.iter_mut().for_each(|s| s.id = outbox.ids().id(&s.harness_session));
    pending.iter_mut().for_each(|p| p.session_id = outbox.ids().id(&p.session_id));
    let register = Register {
        name: cfg.hub.name().unwrap_or_else(|| cfg.name.clone()),
        version: env!("CARGO_PKG_VERSION").to_string(),
        sessions,
        pending,
        spawn_roots: parts.spawner.roots(),
        profiles: parts.spawner.launch_profiles(),
        services: parts.services.names(),
        terminal: cfg.terminal.is_some(),
        harnesses: parts.sessions.harnesses(),
        closed: parts.pending.over_lately(),
        instance: cfg.hub.instance(),
        home: home(),
    };
    tx.send(NodeMessage { body: Some(Body::Register(register)) }).await?;
    let request = cfg.hub.authed(ReceiverStream::new(outbound)).map_err(|e| anyhow!(e))?;
    let mut inbound = client.link(request).await.map_err(refused)?.into_inner();

    let Some(hub_message::Body::Registered(registered)) = inbound.message().await?.and_then(|m| m.body) else {
        bail!("the hub did not answer the registration");
    };
    let (behind, first) = (outbox.is_behind(registered.last_seq), buffer.earlier.is_some());
    buffer.meet(registered.last_seq);
    buffer.ack(registered.last_seq);
    for name in &registered.names {
        outbox.ids().bind(&name.harness_session, &name.id);
    }
    let mut urgent = VecDeque::new();
    // How far the hub has each transcript (item 20). One with less than it once had is a new one, or an
    // earlier one put back: every line goes again, and it keeps those it lacks. None may be before an earlier
    // one of its session, so nothing that was read before this moment is sent.
    if behind {
        tracing::warn!(
            last_seq = registered.last_seq,
            "the hub has less of this node than it had: the transcripts are sent again"
        );
        parts.sessions.stop_reading().await;
        let forgotten = outbox.forget_all(registered.last_seq);
        tokio::pin!(forgotten);
        let mut forgetting = true;
        loop {
            let msg = tokio::select! {
                () = &mut forgotten, if forgetting => {
                    forgetting = false;
                    continue;
                }
                msg = rx.recv(), if forgetting => msg,
                else => rx.try_recv().ok(),
            };
            let Some(msg) = msg else { break };
            let msg = buffer.keep(msg);
            if !matches!(msg.body, Some(Body::Event(_))) {
                urgent.push_back(msg);
            }
        }
        buffer.read_again(registered.last_seq);
        parts.sessions.read_on().await;
    }
    outbox.acked(registered.last_seq);
    if behind || first {
        parts.sessions.catch_up(parts.spawner.boxed_dirs(), std::mem::take(&mut buffer.of));
    }
    let mut keep = tokio::time::interval(Duration::from_secs(3));
    if let Some(who) = saarthi_proto::release::behind(&registered.version, env!("CARGO_PKG_VERSION")) {
        tracing::warn!(hub = %registered.version, "the hub is of another release: what is new does not work until {who} is upgraded");
    }
    cfg.hub.calls_this_node(&registered.node_id);
    tracing::info!(node_id = %registered.node_id, resending = buffer.events.len(), "registered with the hub");
    *backoff = MIN_BACKOFF;
    parts.pending.linked(true);
    // What waits now is the hub's before it answers for this machine again, or a client would miss it there.
    let (waited, linked) = (buffer.events.back().map_or(0, |e| e.seq), Instant::now());
    let mut here = false;

    // What is to go to the hub, in order: the buffer's events first, then whatever the
    // outbox brings. It is sent while the hub's acks are read: a node that resent a large
    // buffer before reading any let the acks pile up until the link broke, every time.
    let mut queue: VecDeque<NodeMessage> =
        buffer.events.iter().map(|e| NodeMessage { body: Some(Body::Event(e.clone())) }).collect();
    // Everything but events goes ahead of them: a command's answer, a session's state, a
    // request waiting on the person. Behind a backlog of transcript lines (55,850 after an
    // upgrade) an account switch's answer came after the hub had stopped waiting for it.
    buffer.forget_old_answers();
    urgent.retain(|m: &NodeMessage| !matches!(m.body, Some(Body::CommandResult(_))));
    urgent.extend(buffer.answers.iter().map(|(_, msg)| msg.clone()));
    loop {
        if !here && (buffer.events.front().is_none_or(|e| e.seq > waited) || linked.elapsed() >= CATCH_UP) {
            here = true;
            outbox.hub_is_here();
        }
        tokio::select! {
            permit = tx.reserve(), if !urgent.is_empty() || !queue.is_empty() => {
                let permit = permit.map_err(|_| anyhow!("the link closed"))?;
                let next = urgent.pop_front().or_else(|| queue.pop_front()).expect("not empty");
                permit.send(named(next, outbox.ids()));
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
            _ = keep.tick() => {
                outbox.save();
                if cfg.hub.look() {
                    bail!("this machine has another identity now");
                }
            }
            reply = inbound.message() => match reply?.ok_or_else(|| anyhow!("the hub closed the link"))?.body {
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
                        let outcome = spawner.probe(p.account.as_ref()).await;
                        if let Err(e) = &outcome {
                            tracing::info!(id = %cmd.id, error = %e, "usage probe failed");
                        }
                        let (ok, windows, error) = match outcome {
                            Ok(windows) => (true, Some(windows), String::new()),
                            Err(e) => (false, None, e),
                        };
                        sessions
                            .command_result(CommandResult {
                                command_id: cmd.id.clone(),
                                ok,
                                error,
                                windows,
                                ..Default::default()
                            })
                            .await;
                    });
                }
                Some(hub_message::Body::Command(cmd)) => commands.take(cmd),
                Some(hub_message::Body::SessionName(name)) => outbox.ids().bind(&name.harness_session, &name.id),
                // What a client opened: served over a stream of its own, so the link keeps flowing (ADR-0052).
                Some(hub_message::Body::OpenTunnel(open)) => {
                    let (services, shell) = (parts.services.clone(), cfg.terminal.clone());
                    tokio::spawn(crate::tunnel::open(cfg.hub.clone(), open, services, shell, cfg.shells.clone()));
                }
                Some(hub_message::Body::Registered(_)) => bail!("registered twice on one stream"),
                None => tracing::debug!("the hub, a newer one, said something that this node does not know"),
            },
        }
    }
}

/// A message with its session called as the hub does. Done as it is sent and not before: an event
/// kept from before the hub said what a session is called goes under that name.
fn named(mut msg: NodeMessage, ids: &Ids) -> NodeMessage {
    match &mut msg.body {
        Some(Body::Session(s)) => s.id = ids.id(&s.harness_session),
        Some(Body::Event(Arrival { event: Some(e), .. })) => e.session = ids.id(&e.session),
        Some(Body::Pending(p)) => p.session_id = ids.id(&p.session_id),
        _ => {}
    }
    msg
}

/// A command with its session called as its harness does. One that is to start gets such an id here; a
/// session this node does not know keeps the hub's, and the command says that there is none.
pub(crate) fn own(mut cmd: Command, ids: &Ids) -> Command {
    use command::Action;
    match &cmd.action {
        // Asked again, it may have one.
        Some(Action::Spawn(_) | Action::Fork(_)) if !cmd.again => {
            ids.bind(&uuid::Uuid::new_v4().to_string(), &cmd.session_id)
        }
        Some(
            Action::Resume(Resume { harness_session, .. }) | Action::ReadMemory(ReadMemory { harness_session, .. }),
        ) if !harness_session.is_empty() => ids.bind(harness_session, &cmd.session_id),
        _ => {}
    }
    if let Some(own) = ids.own(&cmd.session_id) {
        cmd.session_id = own;
    }
    cmd
}

/// Carries out one command from the hub. Ok carries a note for the person, if any. `holder`
/// is the shell holder's socket when the node offers a terminal (ADR-0078).
/// What waits before it begins, and is not cut once it has, begins by `by` or not at all.
///
/// `labels` are those of a session that somebody at the machine starts, whom the hub does not know of.
pub(crate) async fn act(
    cmd: &Command,
    parts: &Parts,
    holder: Option<&std::path::Path>,
    by: Instant,
    labels: Option<&std::collections::HashMap<String, String>>,
) -> CommandResult {
    let mut gone = false;
    let mut shells = Vec::new();
    let mut queued = String::new();
    let mut fork_in = String::new();
    let mut output = crate::tasks::Written::default();
    let mut wanted = None;
    let mut carried = Carried::default();
    let mut folder = None;
    let mut models = None;
    let mut tasks = Vec::new();
    let mut commands = Vec::new();
    let Parts { sessions, pending, wrappers, spawner, keep_awake, queue, .. } = parts;
    let controls = parts.controls();
    let id = &cmd.session_id;
    // Where a session that asks for a start may have it.
    let within = match cmd.for_session.as_str() {
        "" => Ok(None),
        asks => match sessions.outbox().ids().own(asks) {
            Some(own) => spawner.keeps_to(&own).await,
            None => Err(Refusal::refused("Spawn", "the node does not know the session that asks for this")),
        },
    };
    let outcome: Outcome = match &cmd.action {
        Some(command::Action::Spawn(_) | command::Action::Resume(_) | command::Action::Fork(_)) if within.is_err() => {
            Err(within.expect_err("just asked"))
        }
        Some(command::Action::Resolve(r)) => pending.resolve(r, &cmd.by).await.map(|()| String::new()),
        // A question the node still holds is answered through what opened it; one whose hold ended
        // waits in the harness's own dialog (item 27).
        Some(command::Action::AnswerQuestion(a)) => answer_question(&controls, pending, cmd, a, by).await,
        Some(command::Action::Prompt(p)) => match with_photos(sessions, spawner, &parts.uploads, id, p).await {
            Err(e) => Err(Refusal::invalid(e)),
            Ok(text) => match fits(sessions, spawner, id, &text).await {
                Err(why) => Err(why),
                Ok((text, takes)) => {
                    let waits = p.queue && (sessions.busy(id).await || wrappers.dialog(id).await.is_some());
                    if takes == Takes::Now && !waits && !queue.goes_first(id).await {
                        controls.of(id, by).await.prompt(&text).await
                    } else {
                        queued = queue.push(id, &text, p.queue).await;
                        Ok(String::new())
                    }
                }
            },
        },
        Some(command::Action::SetModel(m)) if !sessions.harness_of(id).await.accepts(&m.model, &m.effort) => {
            Err(Refusal::invalid(format!("not a model or effort Claude Code takes: {:?} {:?}", m.model, m.effort)))
        }
        Some(command::Action::SetModel(m)) => controls.of(id, by).await.set_model(&m.model, &m.effort).await,
        Some(command::Action::ReadMemory(m)) => {
            wanted = Some(spawner.for_a_fork(id, &m.cwd, m.skip).await);
            Ok(String::new())
        }
        Some(command::Action::Fork(f)) => {
            let account = f.account.as_ref().map_or("", |a| &a.name);
            let under = (f.profile.as_str(), f.permission_mode.as_str(), account);
            let before = sessions.begun().begins(id, under, &f.bounds, &f.extras, None);
            let done = spawner.fork(id, f, within.ok().flatten().as_deref()).await;
            if done.is_err() {
                sessions.begun().takes_back(id, before);
            }
            done.map(|c| {
                carried = c;
                String::new()
            })
        }
        Some(command::Action::SwitchAccount(a)) if a.account.is_empty() => {
            Err(Refusal::invalid("name one of the hub's accounts to move the session to"))
        }
        Some(command::Action::SwitchAccount(a)) => controls.of(id, by).await.switch_account(&a.account).await,
        Some(command::Action::SetPermissionMode(m))
            if !sessions.harness_of(id).await.caps(Origin::Spawned).modes.contains(&m.mode) =>
        {
            let harness = sessions.harness_of(id).await;
            let modes = harness.caps(Origin::Spawned).modes;
            Err(match modes.is_empty() {
                true => Refusal::unsupported("mode", format!("{} keeps the mode that it was started in", harness.id())),
                false => Refusal::invalid(format!("{:?} is none of its modes: {}", m.mode, modes.join(", "))),
            })
        }
        Some(command::Action::SetPermissionMode(m)) => controls.of(id, by).await.set_mode(&m.mode).await,
        Some(command::Action::TaskOutput(t)) if !crate::tasks::valid_id(&t.task_id) => {
            Err(Refusal::invalid(format!("not a background shell's id: {:?}", t.task_id)))
        }
        Some(command::Action::StopTask(t)) if !crate::tasks::valid_id(&t.task_id) => {
            Err(Refusal::invalid(format!("not a background shell's id: {:?}", t.task_id)))
        }
        Some(command::Action::TaskOutput(t)) => {
            controls.of(id, by).await.task_output(&t.task_id, &t.from).await.map(|o| {
                output = o;
                String::new()
            })
        }
        Some(command::Action::LookAtTasks(_)) => {
            tasks = sessions.look_at_tasks(id).await;
            Ok(String::new())
        }
        Some(command::Action::ListCommands(_)) => controls.of(id, by).await.commands().await.map(|all| {
            commands = all.into_iter().map(slash).collect();
            String::new()
        }),
        Some(command::Action::StopTask(t)) => controls.of(id, by).await.stop_task(&t.task_id).await,
        Some(command::Action::Unqueue(u)) => match queue.take(id, &u.queued_id).await {
            Some(q) if u.send => {
                let sent = tokio::time::timeout_at(by, async { controls.of(id, by).await.prompt(&q.text).await }).await;
                let sent = sent.unwrap_or_else(|_| Err("it could not be sent in time, and is still queued".into()));
                if sent.is_err() {
                    queue.unshift(id, q).await;
                }
                sent
            }
            Some(_) => Ok(String::new()),
            None => {
                gone = true;
                Ok("it was no longer queued".into())
            }
        },
        Some(command::Action::Interrupt(i)) => {
            let it = controls.of(id, by).await;
            match (&i.then_prompt, fits(sessions, spawner, id, i.then_prompt.as_deref().unwrap_or_default()).await) {
                (None, _) => it.interrupt(None).await,
                (_, Err(why)) => Err(why),
                (_, Ok((then, Takes::Now))) if !spawner.hidden(id).await => it.interrupt(Some(&then)).await,
                // What is broken off is not over at once.
                (_, Ok((then, _))) => {
                    let done = it.interrupt(None).await;
                    if done.is_ok() && !then.trim().is_empty() {
                        queued = queue.push_first(id, &then).await;
                    }
                    done
                }
            }
        }
        // Nothing of it runs here: the node restarted since, or it was never this node's.
        Some(command::Action::Kill(_)) if sessions.pid(id).await.is_none() => {
            gone = true;
            Ok("it was not running on this node any more; it is marked ended".into())
        }
        Some(command::Action::Kill(_)) => controls.of(id, by).await.kill().await,
        Some(command::Action::Spawn(s)) => {
            let account = s.account.as_ref().map_or("", |a| &a.name);
            let under = (s.profile.as_str(), s.permission_mode.as_str(), account);
            let before = sessions.begun().begins(id, under, &s.bounds, &s.extras, labels.cloned());
            let given = Given { within: within.ok().flatten(), ..Given::new(&s.bounds, &s.extras) };
            let (mode, profile) = (&s.permission_mode, &s.profile);
            let done = spawner
                .spawn(&s.harness, id, &s.cwd, &s.prompt, &s.model, s.create, mode, profile, s.account.as_ref(), &given)
                .await;
            match (&done, labels) {
                (Err(_), _) => sessions.begun().takes_back(id, before),
                (Ok(()), Some(_)) => sessions.tell_begun().await,
                (Ok(()), None) => {}
            }
            done.map(|()| String::new())
        }
        Some(command::Action::Resume(r)) => {
            let account = r.account.as_ref().map_or("", |a| &a.name);
            let under = (r.profile.as_str(), r.permission_mode.as_str(), account);
            let before = sessions.begun().begins(id, under, &r.bounds, &r.extras, None);
            let given = Given { within: within.ok().flatten(), ..Given::new(&r.bounds, &r.extras) };
            let done = spawner
                .resume(
                    &r.harness,
                    id,
                    &r.cwd,
                    &r.prompt,
                    &r.model,
                    r.account.as_ref(),
                    &r.profile,
                    &r.last_line_id,
                    &r.permission_mode,
                    &given,
                )
                .await
                .and_then(|done| match done {
                    Resumed::InPlace => Ok(String::new()),
                    Resumed::Fork { cwd, why } => {
                        fork_in = cwd;
                        Err(why.into())
                    }
                });
            if done.is_err() {
                sessions.begun().takes_back(id, before);
            }
            done
        }
        Some(command::Action::SetKeepAwake(k)) => {
            keep_awake.store(k.on, Ordering::Relaxed);
            tracing::info!(on = k.on, "keep-awake switched from a client");
            Ok(String::new())
        }
        Some(command::Action::LookAtFolder(f)) => spawner.folder(&f.harness, &f.cwd, None, &cmd.by).await.map(|f| {
            folder = Some(f);
            String::new()
        }),
        Some(command::Action::TrustFolder(f)) => {
            spawner.folder(&f.harness, &f.cwd, Some(&f.seen), &cmd.by).await.map(|f| {
                folder = Some(f);
                String::new()
            })
        }
        Some(command::Action::ListModels(l)) => spawner.models(&l.harness).await.map(|all| {
            models = Some(told(all));
            String::new()
        }),
        Some(command::Action::Probe(_)) => Err("a probe is run apart".into()),
        Some(command::Action::ListShells(_)) | Some(command::Action::KillShell(_)) if holder.is_none() => {
            Err(Refusal::unsupported("terminal", "this node offers no terminal: it runs without --terminal"))
        }
        // No holder answering holds no shells.
        Some(command::Action::ListShells(_)) => match crate::shells::connect(holder.unwrap()).await {
            Ok(mut c) => match c.list(saarthi_proto::shells::v1::ListRequest {}).await {
                Ok(r) => {
                    shells = r.into_inner().shells;
                    Ok(String::new())
                }
                Err(e) => Err(format!("the shell holder: {}", e.message()).into()),
            },
            Err(_) => Ok(String::new()),
        },
        Some(command::Action::KillShell(k)) => match crate::shells::connect(holder.unwrap()).await {
            Ok(mut c) => match c.kill(saarthi_proto::shells::v1::KillRequest { id: k.shell_id.clone() }).await {
                Ok(r) if r.get_ref().killed => Ok(String::new()),
                Ok(_) => Err(Refusal::missing("no such shell: it ended or was killed")),
                Err(e) => Err(format!("the shell holder: {}", e.message()).into()),
            },
            Err(_) => Err(Refusal::missing("no such shell: the shell holder is not running")),
        },
        None => {
            let why =
                "this node does not know what it is asked, as the hub is newer: upgrade saarthi-node on that machine";
            Err(Refusal::unsupported("command", why))
        }
    };
    if let Err(e) = &outcome {
        tracing::info!(id = %cmd.id, session = %cmd.session_id, error = %e, "command refused");
    }
    let (note, refusal) = match outcome {
        Ok(note) => (note, None),
        Err(refusal) => (String::new(), Some(refusal)),
    };
    let wanted = wanted.unwrap_or_default();
    let result = CommandResult {
        command_id: cmd.id.clone(),
        note,
        gone,
        queued,
        fork_in,
        shells,
        output: output.text,
        truncated: output.cut,
        next: output.next,
        anew: output.anew,
        memory: wanted.memory,
        last_line_id: wanted.last_line,
        standing: Some(wanted.standing),
        memory_added: carried.added,
        memory_kept: carried.kept,
        folder,
        models,
        tasks,
        commands,
        ..Default::default()
    };
    match refusal {
        None => CommandResult { ok: true, ..result },
        Some(r) => r.on(result),
    }
}

/// The prompt's text, with its photos saved where the session can read them and their paths
/// added (ADR-0071).
async fn with_photos(
    sessions: &Sessions,
    spawner: &Spawner,
    uploads: &std::path::Path,
    id: &str,
    p: &saarthi_proto::node::v2::Prompt,
) -> Result<String, String> {
    if p.attachments.is_empty() {
        return Ok(p.text.clone());
    }
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("not a session id".into());
    }
    let profile = sessions.profile(id).await;
    let own = spawner.profiles().get(&profile).ok().flatten().and_then(|p| p.own(id));
    let dir = crate::uploads::dir(uploads, own.as_ref().map(|o| &*o.dir), id);
    if let Some(own) = &own {
        own.make(&dir)?;
    }
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let (text, photos) = (p.text.clone(), p.attachments.clone());
    tokio::task::spawn_blocking(move || crate::uploads::save(&dir, own.as_ref().map(|o| &*o.dir), &text, &photos, now))
        .await
        .map_err(|e| e.to_string())?
}

/// A prompt as a session can be given it, and whether it takes it now; or why it takes it never.
async fn fits(sessions: &Sessions, spawner: &Spawner, id: &str, text: &str) -> Result<(String, Takes), Refusal> {
    if sessions.origin(id).await == Origin::Wrapped {
        let harness = sessions.harness_of(id).await;
        let text = harness.terminal().map_or(Ok(text.into()), |t| t.typed(text)).map_err(Refusal::invalid)?;
        return Ok((text, Takes::Now));
    }
    match spawner.takes(id, text).await {
        Takes::Never(why) => Err(Refusal::invalid(why)),
        takes => Ok((text.into(), takes)),
    }
}

/// Starts delivering prompts queued while their sessions work, as each is next idle.
pub fn run_queue(parts: &Parts) -> tokio::task::JoinHandle<()> {
    let controls = parts.controls();
    tokio::spawn(crate::queue::run(parts.queue.clone(), move |id: String, text: String| {
        let controls = controls.clone();
        async move { controls.of(&id, Instant::now() + TURN_WAIT).await.prompt(&text).await }
    }))
}

/// Answers a session's open question: the node's hold on it if it has one, else at its terminal.
async fn answer_question(
    controls: &Controls,
    pending: &Pending,
    cmd: &Command,
    a: &saarthi_proto::node::v2::AnswerQuestion,
    by: Instant,
) -> Outcome {
    let (id, answers) = (cmd.session_id.as_str(), a.answers.clone().unwrap_or_default());
    let held = pending.snapshot().await.into_iter().find(|p| p.session_id == id && p.kind() == PendingKind::Question);
    if let Some(p) = held {
        let r = saarthi_proto::event::v1::Resolution {
            pending_id: p.id,
            decision: Some(saarthi_proto::event::v1::resolution::Decision::Answers(answers)),
        };
        return pending.resolve(&r, &cmd.by).await.map(|()| String::new());
    }
    let picks = answers.answers.into_iter().map(|(q, v)| (q, v.values)).collect();
    controls.of(id, by).await.answer(&picks).await
}

/// The models of a harness as the hub is told of them.
fn slash(c: saarthi_harness::Command) -> saarthi_proto::control::v2::SlashCommand {
    use saarthi_harness::Whose;
    use saarthi_proto::control::v2::CommandKind;
    let kind = match c.whose {
        Whose::Agent => CommandKind::Agent,
        Whose::Person => CommandKind::Person,
        Whose::Project => CommandKind::Project,
        Whose::Extension => CommandKind::Extension,
        Whose::Server => CommandKind::Server,
    };
    let (name, description, hint) = (c.name, c.description, c.hint);
    saarthi_proto::control::v2::SlashCommand { name, description, hint, kind: kind.into() }
}

fn told(all: saarthi_harness::Listed) -> saarthi_proto::control::v2::ModelsResponse {
    let model = |m: saarthi_harness::ListedModel| saarthi_proto::control::v2::Model {
        id: m.id,
        name: m.name,
        efforts: m.efforts,
        context: m.context,
        ..Default::default()
    };
    saarthi_proto::control::v2::ModelsResponse {
        models: all.models.into_iter().map(model).collect(),
        usual: all.usual,
        ..Default::default()
    }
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

    #[test]
    fn a_hub_of_029_is_named_as_what_it_is() {
        // What a hub answers that has no such service.
        assert!(refused(tonic::Status::unimplemented("")).to_string().contains("upgrade the hub"));
        assert_eq!(refused(tonic::Status::unavailable("x")).to_string(), "opening the link");
    }

    fn event(seq: u64) -> NodeMessage {
        NodeMessage { body: Some(Body::Event(Arrival { seq, ..Default::default() })) }
    }

    /// When the marks are written that say that all is to be sent again, the lines that waited are off the disk
    /// already. The marks go into a pipe here, which holds their writer until somebody reads.
    #[tokio::test(flavor = "multi_thread")]
    async fn lines_to_be_read_again_leave_the_disk_before_the_marks_go_back() {
        let dir = tempfile::tempdir().unwrap();
        let (unacked, pipe) = (dir.path().join("unacked"), dir.path().join("transcripts.json.tmp"));
        let outbox = Outbox::new(1).0;
        outbox.remember_in(dir.path().join("transcripts.json"));
        let mut b = Buffer {
            events: VecDeque::new(),
            held: Vec::new(),
            log: Unacked::open(Some(&unacked)).0,
            answers: VecDeque::new(),
            cap: 9,
            dropped: 0,
            of: Default::default(),
            earlier: None,
            outbox: outbox.clone(),
        };
        let mut line = event(5);
        let Some(Body::Event(a)) = &mut line.body else { unreachable!() };
        a.record = Some(v2::Record { kind: RecordKind::Line.into(), ..Default::default() });
        b.keep(line);
        assert_eq!(Unacked::open(Some(&unacked)).1.len(), 1);
        let name = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let going = tokio::spawn(async move {
            outbox.forget_all(3).await;
            b.read_again(3);
        });
        let read = tokio::task::spawn_blocking(move || {
            let mut marks = std::fs::File::open(pipe).unwrap();
            let left = Unacked::open(Some(&unacked)).1.len();
            std::io::copy(&mut marks, &mut std::io::sink()).unwrap();
            left
        });
        assert_eq!(read.await.unwrap(), 0, "a line waits that the marks do not know of");
        going.await.unwrap();
    }

    #[test]
    fn buffer_drops_acked_and_oldest() {
        let mut b = Buffer {
            events: VecDeque::new(),
            held: Vec::new(),
            log: Default::default(),
            answers: VecDeque::new(),
            cap: 3,
            dropped: 0,
            of: Default::default(),
            earlier: None,
            outbox: Outbox::new(1).0,
        };
        for seq in 1..=4 {
            b.keep(event(seq));
        }
        assert_eq!(b.events.iter().map(|e| e.seq).collect::<Vec<_>>(), [2, 3, 4]);
        assert_eq!(b.dropped, 1);
        b.ack(3);
        assert_eq!(b.events.iter().map(|e| e.seq).collect::<Vec<_>>(), [4]);
        b.ack(4);
        // A line is not dropped, or what comes after it would be taken for all there is.
        let mut line = event(5);
        let Some(Body::Event(a)) = &mut line.body else { unreachable!() };
        a.record = Some(v2::Record { kind: RecordKind::Line.into(), ..Default::default() });
        b.keep(line);
        (6..=9).for_each(|seq| drop(b.keep(event(seq))));
        assert_eq!(b.events.iter().map(|e| e.seq).collect::<Vec<_>>(), [5, 8, 9]);
    }
}
