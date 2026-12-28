//! What the hub knows only while it runs: which nodes are linked now, the commands waiting
//! for a node's answer, and the stream of changes clients watch.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use saarthi_proto::control::v1::{Update, update};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::{Away, Unsupported, Unsure};
use saarthi_proto::event::v1::LaunchProfile;
use saarthi_proto::failure::fail;
use saarthi_proto::node::v2::open_tunnel::What;
use saarthi_proto::node::v2::{
    Command, CommandResult, HubMessage, OpenTunnel, TunnelDown, command, hub_message, tunnel_up,
};
use tokio::sync::{Mutex, OnceCell, broadcast, mpsc, oneshot, watch};
use tokio::time::Instant;
use tonic::Status;

use crate::db::{Asker, Known};
use crate::record::Stored;

/// How long a client waits for a node to act on a command.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);

/// How often it is looked whether a node that is waited for has linked anew.
const LINK_LOOK: Duration = Duration::from_secs(1);

/// The same for a fork or a resume, whose node may have the whole conversation to fetch first
/// (422 MB is the largest seen). The node gives that up after three minutes (`FETCH_WAIT` in its
/// `hub_client.rs`), before it starts anything, so its answer comes first.
pub const CARRY_TIMEOUT: Duration = Duration::from_secs(4 * 60);

/// How long a tunnel waits for the node to dial it back (ADR-0052).
const DIAL_TIMEOUT: Duration = Duration::from_secs(20);

/// Of how many sessions what was looked at is kept, at most.
const SEEN: usize = 1024;

/// Nothing was done, as the node is not there; [`Hub::away`](crate::node_service::Hub::away) says which.
fn away(why: &str) -> Status {
    fail(why, Why::Away(Away::default()))
}

fn unsure(why: &str) -> Status {
    fail(why, Why::Unsure(Unsure {}))
}

pub type ToNode = mpsc::Sender<Result<HubMessage, Status>>;

/// What comes up a tunnel for the client.
pub type FromNode = mpsc::Receiver<Result<tunnel_up::Body, Status>>;

/// What goes down it, once the client has opened it.
pub type FromClient = mpsc::Receiver<Result<TunnelDown, Status>>;

/// A tunnel waiting for the node to dial it back.
pub struct Waiting {
    pub node_id: String,
    pub down: FromClient,
    pub to_client: mpsc::Sender<Result<tunnel_up::Body, Status>>,
    /// It is a command, whose end is said.
    pub exec: bool,
}

/// What the hub tells whoever watches it.
#[derive(Clone)]
pub enum News {
    Is(Box<Update>),
    /// A session is no more.
    Gone(String),
    /// A session waits for its turn at a quota (ADR-0111), or does no more.
    Waits(String),
    /// The policies are others: who may see and do what is to be asked anew.
    Rights,
    /// A mark that each watcher says it has come to ([`Live::heard`]).
    Mark(u64),
}

/// Those that watch, and are waited for before a prompt is answered for.
#[derive(Default)]
struct Ears {
    /// How many marks there were.
    marks: u64,
    all: Vec<Ear>,
}

struct Ear {
    /// The last mark it came to.
    at: watch::Receiver<u64>,
    /// It took too long to come to one, and is not waited for until it has come to the latest.
    late: bool,
}

/// Sessions as the record has them, each with who asks a person on it.
pub type Seen = Arc<OnceCell<Vec<(Known, Option<Asker>)>>>;

pub struct Live {
    nodes: Mutex<HashMap<String, NodeLink>>,
    /// By the command's id, with the node that was asked.
    waiting: Mutex<HashMap<String, (String, oneshot::Sender<CommandResult>)>>,
    tunnels: Mutex<HashMap<String, Waiting>>,
    links: AtomicU64,
    /// The stream each node is served on, by its token's name, to be over before the next one's registration is taken.
    serving: Mutex<HashMap<String, Serving>>,
    news: broadcast::Sender<News>,
    ears: std::sync::Mutex<Ears>,
    /// What those who watch look at, by a session's id or all that live by none, until something is said of it.
    seen: std::sync::Mutex<HashMap<String, Seen>>,
    /// Newly stored events, for session streams.
    events: broadcast::Sender<Arc<Stored>>,
}

/// A node's stream while it is served: `stop` ends that for a newer one, or without one when it is dropped, and `over`
/// comes back when it has ended.
pub struct Serving {
    pub stop: oneshot::Sender<()>,
    pub over: oneshot::Receiver<()>,
    /// The start of the node that this is of, as it says.
    pub instance: String,
}

struct NodeLink {
    link: u64,
    tx: ToNode,
    offers: Offers,
}

/// What a node said it offers when it registered.
#[derive(Clone, Default)]
pub struct Offers {
    /// Where it allows spawning.
    pub spawn_roots: Vec<String>,
    pub profiles: Vec<LaunchProfile>,
    /// The harnesses it starts sessions of, the first when none is named.
    pub harnesses: Vec<String>,
    /// The local services it offers through the hub (ADR-0052).
    pub services: Vec<String>,
    /// Whether it offers a shell (ADR-0054).
    pub terminal: bool,
}

impl Live {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            nodes: Mutex::new(HashMap::new()),
            waiting: Mutex::new(HashMap::new()),
            tunnels: Mutex::new(HashMap::new()),
            links: AtomicU64::new(0),
            serving: Mutex::new(HashMap::new()),
            news: broadcast::channel(1024).0,
            ears: Default::default(),
            seen: Default::default(),
            events: broadcast::channel(4096).0,
        })
    }

    /// Serves a node on a new stream, once nothing of its older one is taken any more. What that one still
    /// held is older than the registration, and what it had of events the node sends again.
    pub async fn serve(&self, node: &str, new: Serving) {
        let older = self.serving.lock().await.insert(node.to_string(), new);
        if let Some(older) = older {
            let _ = older.stop.send(());
            let _ = older.over.await;
        }
    }

    /// Whether another start of a node is served under this name now.
    pub async fn is_served_to_another(&self, name: &str, instance: &str) -> bool {
        self.serving.lock().await.get(name).is_some_and(|s| s.instance != instance && !s.stop.is_closed())
    }

    /// Ends the links of the nodes whose names begin so.
    pub async fn stop_serving(&self, prefix: &str) {
        self.serving.lock().await.retain(|name, _| !name.starts_with(prefix));
    }

    /// Marks a node linked through `tx`, replacing an older link of the same node. The
    /// returned number identifies this link for `unlink`.
    pub async fn link(&self, node_id: &str, tx: ToNode, offers: Offers) -> u64 {
        let link = self.links.fetch_add(1, Ordering::Relaxed);
        self.nodes.lock().await.insert(node_id.to_string(), NodeLink { link, tx, offers });
        link
    }

    /// Marks a node unlinked unless a newer link has taken its place.
    pub async fn unlink(&self, node_id: &str, link: u64) -> bool {
        let mut nodes = self.nodes.lock().await;
        if nodes.get(node_id).is_some_and(|n| n.link == link) {
            nodes.remove(node_id);
            return true;
        }
        false
    }

    /// What a linked node offers; None when it is not linked.
    pub async fn offers(&self, node_id: &str) -> Option<Offers> {
        self.nodes.lock().await.get(node_id).map(|n| n.offers.clone())
    }

    /// The harness that a start at a node means which names none: its first, and Claude Code where that is not there. Another agent
    /// never stands in for it.
    pub async fn unnamed(&self, node_id: &str) -> String {
        let first = self.offers(node_id).await.and_then(|o| o.harnesses.into_iter().next()).unwrap_or_default();
        let another = saarthi_harness::KNOWN.iter().any(|h| h.id() == first && first != crate::db::CLAUDE);
        if another { crate::db::CLAUDE.into() } else { first }
    }

    /// The harnesses that the node linked through `tx` offers from now on.
    pub async fn offers_now(&self, node_id: &str, tx: &ToNode, harnesses: Vec<String>) {
        let mut nodes = self.nodes.lock().await;
        if let Some(n) = nodes.get_mut(node_id).filter(|n| n.tx.same_channel(tx)) {
            n.offers.harnesses = harnesses;
        }
    }

    /// Asks a node to open something for a client: it waits under a fresh id until the node dials its
    /// tunnel back, and is answered with a failure if it does not in time. What the node says comes, and beside it
    /// something else may be said to the client while the tunnel stands.
    pub async fn open_tunnel(
        self: &Arc<Self>,
        node_id: &str,
        what: What,
        down: FromClient,
    ) -> Result<(FromNode, mpsc::WeakSender<Result<tunnel_up::Body, Status>>), Status> {
        let tx = match self.nodes.lock().await.get(node_id) {
            None => return Err(away("the node is not connected")),
            Some(n) => match &what {
                What::Service(s) if !n.offers.services.contains(&s.service) => {
                    return Err(Status::not_found(format!("the node offers no service named {}", s.service)));
                }
                What::Terminal(_) | What::Exec(_) if !n.offers.terminal => {
                    return Err(fail(
                        "the node offers no terminal: it runs without --terminal",
                        Why::Unsupported(Unsupported { what: "terminal".into() }),
                    ));
                }
                _ => n.tx.clone(),
            },
        };
        let id = uuid::Uuid::new_v4().simple().to_string();
        let (to_client, from_node) = mpsc::channel(64);
        let also = to_client.downgrade();
        self.tunnels.lock().await.insert(
            id.clone(),
            Waiting { node_id: node_id.to_string(), down, to_client, exec: matches!(what, What::Exec(_)) },
        );
        let open = OpenTunnel { id: id.clone(), what: Some(what) };
        if tx.send(Ok(HubMessage { body: Some(hub_message::Body::OpenTunnel(open)) })).await.is_err() {
            self.tunnels.lock().await.remove(&id);
            return Err(away("the node went away"));
        }
        let live = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(DIAL_TIMEOUT).await;
            if let Some(w) = live.tunnels.lock().await.remove(&id) {
                let _ = w.to_client.send(Err(Status::deadline_exceeded("the node did not open it in time"))).await;
            }
        });
        Ok((from_node, also))
    }

    /// The tunnel a node dialled back, if it is waiting and is that node's.
    pub async fn take_tunnel(&self, id: &str, node_id: &str) -> Option<Waiting> {
        let mut tunnels = self.tunnels.lock().await;
        if tunnels.get(id).is_some_and(|w| w.node_id == node_id) {
            return tunnels.remove(id);
        }
        None
    }

    /// Sends a command to a node and waits for its result.
    pub async fn command(
        &self,
        node_id: &str,
        session_id: &str,
        action: command::Action,
    ) -> Result<CommandResult, Status> {
        self.command_within(node_id, session_id, action, COMMAND_TIMEOUT).await
    }

    /// The same, waiting up to `timeout`: a usage probe takes a model turn, a fork fetches a
    /// conversation. A node that is away for as long as any command may take is not waited for longer.
    pub async fn command_within(
        &self,
        node_id: &str,
        session_id: &str,
        action: command::Action,
        timeout: Duration,
    ) -> Result<CommandResult, Status> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let cmd = Command { id, session_id: session_id.into(), action: Some(action), ..Default::default() };
        self.carry(node_id, cmd, timeout).await
    }

    /// Has a request decided, `by` whom.
    pub async fn decide(
        &self,
        node_id: &str,
        session_id: &str,
        action: command::Action,
        by: &str,
    ) -> Result<CommandResult, Status> {
        let (id, by) = (uuid::Uuid::new_v4().simple().to_string(), by.to_string());
        let cmd = Command { id, session_id: session_id.into(), action: Some(action), by, ..Default::default() };
        self.carry(node_id, cmd, COMMAND_TIMEOUT).await
    }

    /// The same of a command whose id is the caller's.
    pub(crate) async fn carry(&self, node_id: &str, cmd: Command, timeout: Duration) -> Result<CommandResult, Status> {
        let id = cmd.id.clone();
        let (link, tx) = match self.nodes.lock().await.get(node_id) {
            Some(n) => (n.link, n.tx.clone()),
            None => return Err(away("the node is not connected")),
        };
        // What makes something its node remembers, so it can be asked for again.
        let makes = matches!(
            cmd.action,
            Some(
                command::Action::Spawn(_)
                    | command::Action::Resume(_)
                    | command::Action::Fork(_)
                    | command::Action::Prompt(_)
            )
        );
        let again = makes.then(|| Command { again: true, ..cmd.clone() });
        let (done, result) = oneshot::channel();
        self.waiting.lock().await.insert(id.clone(), (node_id.to_string(), done));
        let sent = tx.send(Ok(HubMessage { body: Some(hub_message::Body::Command(cmd)) })).await;
        let outcome = match sent {
            Err(_) => Err(away("the node went away")),
            Ok(()) => self.answer(node_id, link, again, result, timeout).await,
        };
        self.waiting.lock().await.remove(&id);
        outcome
    }

    /// Waits for what a node says to a command sent over its link of this number. On another it is asked `again`, if it
    /// can be: one that was only out of reach is at it still, and one that was restarted knows no more of it and says so.
    async fn answer(
        &self,
        node_id: &str,
        mut link: u64,
        again: Option<Command>,
        mut result: oneshot::Receiver<CommandResult>,
        timeout: Duration,
    ) -> Result<CommandResult, Status> {
        let until = Instant::now() + timeout;
        let mut there = Instant::now();
        loop {
            match tokio::time::timeout_at(until.min(Instant::now() + LINK_LOOK), &mut result).await {
                Ok(result) => {
                    return result.map_err(|_| unsure("the node went away; it may have been done all the same"));
                }
                Err(_) => {
                    let now = self.nodes.lock().await.get(node_id).map(|n| (n.link, n.tx.clone()));
                    if let Some((new, tx)) = now {
                        there = Instant::now();
                        if new != link
                            && let Some(cmd) = &again
                        {
                            link = new;
                            let _ =
                                tx.send(Ok(HubMessage { body: Some(hub_message::Body::Command(cmd.clone())) })).await;
                        }
                    }
                }
            }
            if Instant::now() >= until || there.elapsed() >= COMMAND_TIMEOUT {
                return Err(unsure(
                    "the node did not answer in time; it may have been done all the same, so look before you ask again",
                ));
            }
        }
    }

    /// Hands a node's answer to the client waiting for it. One to what another node was asked is none.
    pub async fn finish(&self, node_id: &str, result: CommandResult) {
        let mut waiting = self.waiting.lock().await;
        if waiting.get(&result.command_id).is_some_and(|(asked, _)| asked == node_id)
            && let Some((_, done)) = waiting.remove(&result.command_id)
        {
            let _ = done.send(result);
        }
    }

    pub fn publish(&self, update: Update) {
        self.tell(News::Is(Box::new(update)));
    }

    pub fn tell(&self, news: News) {
        // Before it is told, so that whoever hears it looks anew.
        let mut seen = self.seen.lock().expect("not poisoned");
        match &news {
            News::Is(update) => match &update.body {
                Some(update::Body::Session(s)) => drop(seen.remove(&s.id)),
                Some(update::Body::Pending(p)) => {
                    drop(p.request.as_ref().and_then(|p| seen.remove(&p.session_id)));
                }
                // It does not say of which session.
                Some(update::Body::PendingClosed(_)) => seen.clear(),
                _ => {}
            },
            News::Gone(id) => drop(seen.remove(id)),
            News::Waits(_) | News::Rights | News::Mark(_) => {}
        }
        if !matches!(news, News::Waits(_) | News::Rights | News::Mark(_)) {
            seen.remove("");
        }
        drop(seen);
        // No subscribers is fine.
        let _ = self.news.send(news);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<News> {
        self.news.subscribe()
    }

    /// Where a session, or by no id all that live, is looked at once for all who watch, after each change of it.
    pub fn seen(&self, id: &str) -> Seen {
        let mut seen = self.seen.lock().expect("not poisoned");
        if seen.len() > SEEN {
            seen.clear();
        }
        seen.entry(id.to_string()).or_default().clone()
    }

    /// Has whoever watches waited for by [`Self::heard`] for as long as this is held, which is told each mark it
    /// comes to.
    pub fn listen(&self) -> watch::Sender<u64> {
        let mut ears = self.ears.lock().expect("not poisoned");
        ears.all.retain(|e| e.at.has_changed().is_ok());
        let (tx, at) = watch::channel(ears.marks);
        ears.all.push(Ear { at, late: false });
        tx
    }

    /// Returns once every watcher has heard what was told so far, or a moment later: one that cannot keep up
    /// holds nobody up, and the next time it is not waited for.
    pub async fn heard(&self) {
        let (mark, mut waits) = {
            let mut ears = self.ears.lock().expect("not poisoned");
            let latest = ears.marks;
            for e in &mut ears.all {
                e.late &= *e.at.borrow() < latest;
            }
            ears.marks += 1;
            let waits: Vec<_> = ears.all.iter().filter(|e| !e.late).map(|e| e.at.clone()).collect();
            (ears.marks, waits)
        };
        self.tell(News::Mark(mark));
        let all = async {
            for at in &mut waits {
                // One whose watch is over is there until the next begins, and comes to nothing at once.
                let _ = at.wait_for(|at| *at >= mark).await;
            }
        };
        if tokio::time::timeout(Duration::from_secs(1), all).await.is_err() {
            for e in &mut self.ears.lock().expect("not poisoned").all {
                e.late |= *e.at.borrow() < mark;
            }
        }
    }

    pub fn publish_event(&self, event: Arc<Stored>) {
        let _ = self.events.send(event);
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<Arc<Stored>> {
        self.events.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_command_is_answered_by_the_node_that_was_asked() {
        let live = Live::new();
        let (tx, mut asked) = mpsc::channel(1);
        live.link("n1", tx, Offers::default()).await;
        let kill = Some(command::Action::Kill(Default::default()));
        let cmd = Command { id: "c".into(), action: kill, ..Default::default() };
        let command = live.carry("n1", cmd, COMMAND_TIMEOUT);
        let answers = async {
            asked.recv().await.unwrap().unwrap();
            let said = |note: &str| CommandResult { command_id: "c".into(), note: note.into(), ..Default::default() };
            live.finish("n2", said("another's")).await;
            live.finish("n1", said("its own")).await;
        };
        let (result, ()) = tokio::join!(command, answers);
        assert_eq!(result.unwrap().note, "its own");
    }
    use saarthi_proto::control::v1::{PendingClosedOnNode, PendingOnNode};
    use saarthi_proto::event::v1::{PendingRequest, Session};

    #[tokio::test]
    async fn what_was_looked_at_is_looked_at_again_once_something_is_said_of_it() {
        let live = Live::new();
        let look = async |id: &str| {
            let mut anew = false;
            let read = async || {
                anew = true;
                Ok::<_, ()>(Vec::new())
            };
            live.seen(id).get_or_try_init(read).await.unwrap();
            anew
        };
        let say = |body| live.publish(Update { body: Some(body) });
        assert!(look("a").await && look("b").await && look("").await);
        assert!(!look("a").await && !look("b").await && !look("").await);
        say(update::Body::Session(Session { id: "a".into(), ..Default::default() }));
        assert!(look("a").await && !look("b").await && look("").await);
        let request = Some(PendingRequest { session_id: "b".into(), ..Default::default() });
        say(update::Body::Pending(PendingOnNode { request, ..Default::default() }));
        assert!(!look("a").await && look("b").await);
        say(update::Body::PendingClosed(PendingClosedOnNode::default()));
        assert!(look("a").await && look("b").await);
        live.tell(News::Gone("a".into()));
        assert!(look("a").await && !look("b").await && look("").await);
    }
}
