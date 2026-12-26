use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use saarthi_proto::control::v2::update::Body;
use saarthi_proto::control::v2::{Draft, Filter, Node, OpenRequest, Session, State, WatchRequest};
use tokio::sync::{Notify, mpsc};
use tokio_stream::Stream;

use crate::facts::RequestClosed;
use crate::hub::Pause;
use crate::{Failure, Hub};

/// Something is another than it was.
#[allow(clippy::large_enum_variant)] // it is matched on at once
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Change {
    /// A machine is there, or is another than it was: as it goes and comes.
    Node(Node),
    /// This client may not see that machine any more.
    NodeLeft(String),
    /// A session is there, or is another than it was, whole. One that ended is told of as such.
    Session(Session),
    /// That session is none of these any more: deleted, relabelled out of the filter, or out of this client's sight. What
    /// was open on it goes with it.
    Left(String),
    /// Something waits for a person.
    Request(OpenRequest),
    /// It does no more. By whom and how it was decided is said if somebody heard it.
    Closed(RequestClosed),
    /// What is typed and not sent on a session, or with none in the form for a new one; empty when it was sent.
    Draft(Draft),
    /// All that there is has been told: at first, and again when the hub is back.
    Ready,
    /// Nothing is heard now, and why. It is asked again by itself; what changes meanwhile is told then.
    Away(String),
}

/// Everything there is, as it was told last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub nodes: HashMap<String, Node>,
    /// The live ones, and those that ended since.
    pub sessions: HashMap<String, Session>,
    /// By their own ids.
    pub requests: HashMap<String, OpenRequest>,
    /// By their sessions' ids, the new-session form's by none.
    pub drafts: HashMap<String, Draft>,
    /// Why nothing is heard now: this may be long over.
    pub away: Option<String>,
}

impl Seen {
    /// Takes in a change; whether it was one.
    pub fn apply(&mut self, change: Change) -> bool {
        fn put<T: PartialEq + Clone>(all: &mut HashMap<String, T>, id: &str, new: T) -> bool {
            all.insert(id.into(), new.clone()).as_ref() != Some(&new)
        }
        match change {
            Change::Node(n) => put(&mut self.nodes, &n.id.clone(), n),
            Change::NodeLeft(id) => self.nodes.remove(&id).is_some(),
            Change::Session(s) => put(&mut self.sessions, &s.id.clone(), s),
            Change::Left(id) => {
                self.requests.retain(|_, r| r.session != id);
                self.drafts.remove(&id);
                self.sessions.remove(&id).is_some()
            }
            Change::Request(r) => put(&mut self.requests, &r.id.clone(), r),
            Change::Closed(c) => self.requests.remove(&c.id).is_some(),
            Change::Draft(d) if d.text.is_empty() => self.drafts.remove(&d.session).is_some(),
            Change::Draft(d) => put(&mut self.drafts, &d.session.clone(), d),
            Change::Ready => self.away.take().is_some(),
            Change::Away(why) => self.away.replace(why).is_none(),
        }
    }

    /// The changes that make this what `now` is.
    fn becomes(&self, mut now: Seen) -> Vec<Change> {
        fn gone<T>(was: &HashMap<String, T>, is: &HashMap<String, T>) -> Vec<String> {
            was.keys().filter(|id| !is.contains_key(*id)).cloned().collect()
        }
        // What is typed on a session that has ended is not said again, and is there.
        let ended = |id: &String| self.sessions.get(id).is_some_and(|s| s.state() == State::Ended);
        for (id, d) in self.drafts.iter().filter(|(id, _)| ended(id) && now.sessions.contains_key(*id)) {
            now.drafts.entry(id.clone()).or_insert_with(|| d.clone());
        }
        let left = gone(&self.sessions, &now.sessions);
        let closed =
            gone(&self.requests, &now.requests).into_iter().filter(|id| !left.contains(&self.requests[id].session));
        let emptied = gone(&self.drafts, &now.drafts).into_iter().filter(|id| !left.contains(id));
        let mut all: Vec<Change> = gone(&self.nodes, &now.nodes).into_iter().map(Change::NodeLeft).collect();
        all.extend(closed.map(|id| Change::Closed(RequestClosed { id, ..Default::default() })));
        all.extend(emptied.map(|session| Change::Draft(Draft { session, ..Default::default() })));
        all.extend(left.iter().cloned().map(Change::Left));
        all.extend(now.nodes.into_values().map(Change::Node));
        all.extend(now.sessions.into_values().map(Change::Session));
        all.extend(now.requests.into_values().map(Change::Request));
        all.extend(now.drafts.into_values().map(Change::Draft));
        all
    }
}

fn change(body: Body) -> Change {
    match body {
        Body::Node(n) => Change::Node(n),
        Body::NodeLeft(id) => Change::NodeLeft(id),
        Body::Session(s) => Change::Session(s),
        Body::Left(id) => Change::Left(id),
        Body::Request(r) => Change::Request(r),
        Body::Closed(c) => Change::Closed(c),
        Body::Draft(d) => Change::Draft(d),
        Body::Ready(_) => Change::Ready,
    }
}

type Told = Result<Change, Failure>;

/// What changes among the machines and sessions, beginning with all there is. A connection that breaks is made again, and
/// what changed meanwhile is told as changes. It ends with a failure when it cannot go on, as with a token that is
/// revoked; one from a file is read again until the hub knows it.
///
/// ```no_run
/// # use saarthi_client::{Change, Failure, Hub, mine};
/// # async fn of(hub: Hub) -> Result<(), Failure> {
/// let mut watch = hub.watch(mine());
/// while let Some(change) = watch.next().await {
///     match change? {
///         Change::Request(r) if r.can_resolve => hub.allow(&r.id).await?,
///         Change::Session(s) => println!("{} is {:?}", s.title, s.state()),
///         Change::Away(why) => eprintln!("{why}"),
///         _ => {}
///     }
/// }
/// # Ok(())
/// # }
/// ```
pub struct Watch {
    told: mpsc::Receiver<Told>,
    again: Again,
}

/// Has a [`Watch`] ask anew at once, in place of waiting for its next try, or for a dead connection to be noticed: for a
/// program that knows that the network is back.
#[derive(Clone, Default)]
pub struct Again(Arc<Notify>);

impl Again {
    pub fn now(&self) {
        self.0.notify_one();
    }
}

pub(crate) fn begin(hub: Hub, filter: Filter) -> Watch {
    // One that is not read holds a prompt up at the hub, so little waits here.
    let (tx, told) = mpsc::channel(64);
    let again = Again::default();
    let asked = again.clone();
    tokio::spawn(async move {
        let over = tx.clone();
        tokio::select! {
            () = over.closed() => {}
            Err(e) = follow(hub, filter, asked, tx) => drop(over.send(Err(e)).await),
        }
    });
    Watch { told, again }
}

/// Tells what changes for good, or until it cannot.
async fn follow(hub: Hub, filter: Filter, again: Again, tx: mpsc::Sender<Told>) -> Result<(), Failure> {
    let (mut held, mut mark, mut pause) = (Seen::default(), String::new(), Pause::endless());
    loop {
        let failure = on(&hub, &filter, &mut held, &mut mark, &again, &tx, &mut pause).await.of_reading();
        // It is opened again at once, and nobody has to know.
        if !matches!(failure, Failure::Again { .. }) && held.apply(Change::Away(failure.to_string())) {
            let _ = tx.send(Ok(Change::Away(failure.to_string()))).await;
        }
        let passed = tokio::select! {
            passed = hub.passes(failure, &mut pause) => passed,
            () = again.0.notified() => Ok(()),
        };
        let failure = match passed {
            Ok(()) => continue,
            Err(e) => e,
        };
        // Whoever changes a token may put the new one there after the old one is revoked.
        if !matches!(failure, Failure::Unauthenticated { .. }) || !hub.renewed().await {
            return Err(failure);
        }
    }
}

/// One stream of them, until it ends.
async fn on(
    hub: &Hub,
    filter: &Filter,
    held: &mut Seen,
    mark: &mut String,
    again: &Again,
    tx: &mpsc::Sender<Told>,
    pause: &mut Pause,
) -> Failure {
    let told = async {
        let known = held.sessions.keys().cloned().collect();
        let ask = WatchRequest { filter: Some(filter.clone()), known, since: mark.clone() };
        let anew = || Failure::Again { message: "asked anew".into() };
        let mut calls = hub.calls()?.watch();
        let mut updates = tokio::select! {
            opened = calls.watch(ask) => opened?.into_inner(),
            () = again.0.notified() => return Err(anew()),
        };
        // Until all is there, what was held stands.
        let mut now = Some(Seen::default());
        while let Some(update) = tokio::select! {
            update = updates.message() => update?,
            () = again.0.notified() => return Err(anew()),
        } {
            let Some(body) = update.body else { continue };
            let changes = match (body, &mut now) {
                (Body::Ready(ready), now) => {
                    pause.heard();
                    *mark = ready.mark;
                    let mut all = held.becomes(now.take().unwrap_or_default());
                    all.push(Change::Ready);
                    all
                }
                (body, Some(now)) => {
                    now.apply(change(body));
                    continue;
                }
                (body, None) => vec![change(body)],
            };
            for change in changes {
                // `Ready` is told each time, also when nobody was told that nothing was heard.
                if (held.apply(change.clone()) || change == Change::Ready) && tx.send(Ok(change)).await.is_err() {
                    break;
                }
            }
        }
        Ok(())
    };
    match told.await {
        Ok(()) => Failure::Unreached { message: "it closed the connection".into() },
        Err(e) => e,
    }
}

impl Watch {
    /// The next change, when there is one. Dropped before that, it loses nothing.
    pub async fn next(&mut self) -> Option<Result<Change, Failure>> {
        self.told.recv().await
    }

    /// To have it ask anew, from elsewhere than where it is read.
    pub fn again(&self) -> Again {
        self.again.clone()
    }

    /// Keeps what it tells, to look at whenever one likes, from any thread: `borrow()` is all there is now, `changed()`
    /// waits for more. It goes on until nobody holds it; when it cannot, `away` says why and `changed()` fails.
    ///
    /// ```no_run
    /// # use saarthi_client::{Hub, mine, v2::State};
    /// # async fn of(hub: Hub) {
    /// let mut seen = hub.watch(mine()).keep();
    /// while seen.changed().await.is_ok() {
    ///     let now = seen.borrow_and_update();
    ///     println!("{} at work", now.sessions.values().filter(|s| s.state() == State::Busy).count());
    /// }
    /// # }
    /// ```
    pub fn keep(mut self) -> tokio::sync::watch::Receiver<Seen> {
        let away = Some("the hub has not answered yet".into());
        let (tx, rx) = tokio::sync::watch::channel(Seen { away, ..Default::default() });
        tokio::spawn(async move {
            loop {
                let told = tokio::select! {
                    () = tx.closed() => return,
                    told = self.next() => told,
                };
                match told {
                    Some(Ok(change)) => tx.send_if_modified(|seen| seen.apply(change)),
                    Some(Err(e)) => tx.send_if_modified(|seen| seen.apply(Change::Away(e.to_string()))),
                    None => return,
                };
            }
        });
        rx
    }
}

impl Stream for Watch {
    type Item = Told;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Told>> {
        self.get_mut().told.poll_recv(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, state: State) -> Change {
        Change::Session(Session { id: id.into(), state: state.into(), ..Default::default() })
    }

    fn request(id: &str, session: &str) -> Change {
        Change::Request(OpenRequest { id: id.into(), session: session.into(), ..Default::default() })
    }

    fn draft(session: &str, text: &str) -> Change {
        Change::Draft(Draft { session: session.into(), text: text.into(), ..Default::default() })
    }

    fn seen(all: impl IntoIterator<Item = Change>) -> Seen {
        let mut seen = Seen::default();
        for change in all {
            seen.apply(change);
        }
        seen
    }

    #[test]
    fn what_changed_unheard_leads_from_what_was_to_what_is() {
        let node = |id: &str| Change::Node(Node { id: id.into(), ..Default::default() });
        let before = [node("n1"), node("n2"), session("goes", State::Busy), session("ends", State::Busy)];
        let was = seen(before.into_iter().chain([
            session("ended", State::Ended),
            session("left", State::Idle),
            request("r1", "goes"),
            request("r2", "left"),
            draft("ended", "kept"),
            draft("goes", "sent"),
            draft("", "form"),
        ]));
        let is =
            [node("n1"), session("goes", State::Idle), session("ends", State::Ended), session("ended", State::Ended)];
        let is = seen(is.into_iter().chain([session("new", State::Busy), request("r3", "new"), draft("", "form 2")]));
        let changes = was.becomes(is.clone());
        // What was open on a session that left goes with it, and what is typed on one that ended is not taken for sent.
        let mut to = was.clone();
        let told: Vec<Change> = changes.into_iter().filter(|c| to.apply(c.clone())).collect();
        assert_eq!(to.drafts.remove("ended").unwrap().text, "kept");
        assert_eq!(to, is);
        let closed = Change::Closed(RequestClosed { id: "r1".into(), ..Default::default() });
        for change in [Change::NodeLeft("n2".into()), Change::Left("left".into()), closed, draft("goes", "")] {
            assert!(told.contains(&change), "{change:?}");
        }
        assert_eq!(told.len(), 9, "{told:?}");
        assert!(is.becomes(is.clone()).into_iter().all(|c| !is.clone().apply(c)));
    }

    #[test]
    fn that_nothing_is_heard_is_a_change_once() {
        let mut seen = Seen::default();
        assert!(seen.apply(Change::Away("gone".into())) && !seen.apply(Change::Away("still".into())));
        assert_eq!(seen.away.as_deref(), Some("still"));
        assert!(seen.apply(Change::Ready) && seen.away.is_none());
    }
}
