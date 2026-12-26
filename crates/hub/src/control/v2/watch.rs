use std::collections::{HashMap, HashSet};

use saarthi_proto::control::v1::update::Body as News1;
use saarthi_proto::control::v1::{PendingClosedOnNode, PendingOnNode};
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::update::Body;
use saarthi_proto::control::v2::*;
use saarthi_proto::failure::fail;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc::Sender;
use tonic::{Request, Response, Status};

use super::internal;
use super::sessions::draft;
use crate::authz::Res;
use crate::control::requests::by_launcher;
use crate::control::{Stream_, async_stream};
use crate::db::{Asked, Asker, Filter as Kept, Known};
use crate::live::{News, Seen};
use crate::node_service::Hub;
use crate::who::Who;

/// What ends a stream that is opened again from where its client is.
pub(super) fn again(why: &str) -> Status {
    fail(why, Why::Again(Again {}))
}

/// The client has gone, or is to be told why it goes no further.
type Over = Option<Status>;

impl Hub {
    /// The sessions that `filter` keeps as the record has them, each with who asks a person on it.
    async fn read(&self, filter: &Kept) -> Result<Vec<(Known, Option<Asker>)>, Status> {
        let ids: Vec<String> = match filter.session.is_empty() {
            true => self.db.sessions(filter).await.map_err(internal)?.into_iter().map(|s| s.id).collect(),
            false => vec![filter.session.clone()],
        };
        let asking = self.asking().await?;
        let known = self.db.sessions_of(&ids).await.map_err(internal)?.into_iter();
        let kept = known.filter(|k| filter.matches(&k.session));
        Ok(kept.map(|k| (asking.get(&k.session.id).copied(), k)).map(|(asked, k)| (k, asked)).collect())
    }

    /// The same of one session, or by no id of all that live, read once after a change for all who watch.
    async fn seen(&self, id: &str) -> Result<Seen, Status> {
        let seen = self.live.seen(id);
        let filter = Kept { session: id.into(), ended: id.is_empty().then_some(false), ..Default::default() };
        seen.get_or_try_init(|| self.read(&filter)).await?;
        Ok(seen)
    }
}

/// One client that watches.
struct Watcher {
    hub: Hub,
    client: Who,
    filter: Kept,
    /// The sessions it was told of, as it was told last.
    shown: HashMap<String, Session>,
    nodes: HashSet<String>,
    /// What its client was told of by an earlier stream, and not yet by this one.
    known: HashSet<String>,
    to: Sender<Result<Update, Status>>,
    /// Told how far it has come.
    at: tokio::sync::watch::Sender<u64>,
}

impl Watcher {
    async fn say(&self, body: Body) -> Result<(), Over> {
        self.to.send(Ok(Update { body: Some(body) })).await.map_err(|_| None)
    }

    /// The newest session that the client may see. The newest of all would tell it how many others begin.
    async fn mark(&self) -> Result<String, Over> {
        let mut before = i64::MAX;
        loop {
            let some = self.hub.db.sessions_before(before).await.map_err(internal)?;
            let Some((last, _)) = some.last() else { return Ok("0".into()) };
            before = *last;
            if let Some((_, s)) = some.iter().find(|(_, s)| self.hub.sees(&self.client, s)) {
                return Ok(s.id.clone());
            }
        }
    }

    /// Every node the client may see. One that it might before has left.
    async fn all_nodes(&mut self) -> Result<(), Over> {
        let rows = self.hub.nodes_for(&self.client).await?;
        let now: HashSet<String> = rows.iter().map(|n| n.id.clone()).collect();
        for id in std::mem::replace(&mut self.nodes, now).difference(&self.nodes) {
            self.say(Body::NodeLeft(id.clone())).await?;
        }
        for row in rows {
            self.say(Body::Node(self.hub.node_for(&self.client, row).await)).await?;
        }
        Ok(())
    }

    /// Says a session as it is, if that is new to the client.
    async fn session(&mut self, k: Known, asked: Option<Asker>) -> Result<(), Over> {
        let s = self.hub.session_for(&self.client, k, asked);
        self.known.remove(&s.id);
        if self.shown.get(&s.id) != Some(&s) {
            self.shown.insert(s.id.clone(), s.clone());
            self.say(Body::Session(s)).await?;
        }
        Ok(())
    }

    /// Looks at a session again: one that is gone, relabelled out of the filter or out of the client's sight has
    /// left, if the client was told of it.
    async fn look(&mut self, id: &str) -> Result<(), Over> {
        let seen = self.hub.seen(id).await?;
        let of = |(k, _): &&(Known, Option<Asker>)| {
            self.filter.matches(&k.session) && self.hub.wants(&self.client, &self.filter, &k.session)
        };
        match seen.get().and_then(|s| s.first()).filter(of) {
            Some((k, asked)) => {
                let new = !self.shown.contains_key(id);
                self.session(k.clone(), *asked).await?;
                // One that comes into the filter or into sight brings what is open on it.
                match new {
                    true => self.on_sessions(Some(id)).await,
                    false => Ok(()),
                }
            }
            None => match self.known.remove(id) | self.shown.remove(id).is_some() {
                true => self.say(Body::Left(id.into())).await,
                false => Ok(()),
            },
        }
    }

    /// Everything there is now. What was named before, and is no more, has left.
    async fn all(&mut self, begins_with: Option<bool>, since: Vec<String>) -> Result<(), Over> {
        self.all_nodes().await?;
        let first = Kept { ended: self.filter.ended.or(begins_with), ..self.filter.clone() };
        let (live, all);
        let now = if first.ended == Some(false) {
            live = self.hub.seen("").await?;
            live.get().expect("just read")
        } else {
            all = self.hub.read(&first).await?;
            &all
        };
        let mut told = HashSet::new();
        for (k, asked) in now.iter().filter(|(k, _)| first.matches(&k.session)) {
            if self.hub.wants(&self.client, &first, &k.session) {
                told.insert(&k.session.id);
                self.session(k.clone(), *asked).await?;
            }
        }
        let before = self.shown.keys().chain(&self.known).chain(&since);
        for id in before.filter(|id| !told.contains(id)).cloned().collect::<Vec<_>>() {
            self.look(&id).await?;
        }
        self.on_sessions(None).await
    }

    /// What is open and what is typed on the session of this id, or on all that the client was told of.
    async fn on_sessions(&self, id: Option<&str>) -> Result<(), Over> {
        for (_, p) in self.hub.open_requests(&self.client).await? {
            if id.is_none_or(|id| p.session_id == id) {
                self.request(p).await?;
            }
        }
        if !self.client.types() {
            return Ok(());
        }
        for d in self.hub.db.drafts(self.client.person()).await.map_err(internal)? {
            let told = self.shown.contains_key(&d.session_id) || d.session_id.is_empty();
            if told && id.is_none_or(|id| d.session_id == id) {
                self.say(Body::Draft(draft(d))).await?;
            }
        }
        Ok(())
    }

    async fn request(&self, p: saarthi_proto::event::v1::PendingRequest) -> Result<(), Over> {
        let Some(s) = self.shown.get(&p.session_id) else { return Ok(()) };
        let asker = self.hub.db.askers().await.map_err(internal)?.remove(&p.id);
        self.say(Body::Request(self.hub.request_for(&self.client, &s.node, &s.harness, s.person.clone(), p, asker)))
            .await
    }

    async fn heard(&mut self, news: News) -> Result<(), Over> {
        match news {
            News::Is(update) => match update.body {
                Some(News1::Node(n)) => {
                    let row = self.hub.db.node(&n.id).await.map_err(internal)?;
                    if let Some(row) = row
                        && self.hub.authz.allows(&self.client, "ViewNode", Res::Node(&row.id), json!({}))
                    {
                        self.nodes.insert(row.id.clone());
                        self.say(Body::Node(self.hub.node_for(&self.client, row).await)).await?;
                    }
                    Ok(())
                }
                Some(News1::Session(s)) => self.look(&s.id).await,
                Some(News1::Pending(PendingOnNode { request: Some(p), .. })) => {
                    self.look(&p.session_id).await?;
                    self.request(p).await
                }
                Some(News1::PendingClosed(PendingClosedOnNode { closed: Some(c), .. })) => {
                    let known = self.hub.db.request(&c.pending_id).await.map_err(internal)?;
                    let Some(Asked { session, closed: Some(closed), .. }) = known else { return Ok(()) };
                    if self.shown.contains_key(&session) {
                        self.say(Body::Closed(by_launcher(closed))).await?;
                    }
                    self.look(&session).await
                }
                // A session's to who is told of it, a new-session form's to its person's clients.
                Some(News1::Draft(d)) if self.client.types() => {
                    let own = d.session_id.is_empty() && self.hub.person(&d.by) == self.client.person();
                    match own || self.shown.contains_key(&d.session_id) {
                        true => self.say(Body::Draft(draft(d))).await,
                        false => Ok(()),
                    }
                }
                _ => Ok(()),
            },
            News::Gone(id) | News::Waits(id) => self.look(&id).await,
            News::Rights => self.all(Some(false), Vec::new()).await,
            News::Mark(mark) => {
                self.at.send_replace(mark);
                Ok(())
            }
        }
    }
}

#[tonic::async_trait]
impl watch_server::Watch for Hub {
    type WatchStream = Stream_<Update>;

    async fn watch(&self, request: Request<WatchRequest>) -> Result<Response<Self::WatchStream>, Status> {
        let client = self.client(&request)?;
        let WatchRequest { filter, known, since } = request.into_inner();
        let filter = filter.unwrap_or_default();
        // It begins with the live ones alone, unless it is told otherwise.
        let begins_with = (filter.life() == Life::Unspecified).then_some(false);
        let filter = self.filter_of(&client, Some(filter)).await?;
        // Before anything is read, so that no change falls between.
        let mut news = self.live.subscribe();
        let at = self.live.listen();
        let hub = self.clone();
        Ok(Response::new(async_stream(move |to| async move {
            let (shown, nodes) = Default::default();
            let known = known.into_iter().collect();
            let mut watcher = Watcher { hub, client, filter, shown, nodes, known, to, at };
            let watch = async {
                // Read first, so that one that begins meanwhile is after it.
                let mark = watcher.mark().await?;
                let since = match since.as_str() {
                    "" => Vec::new(),
                    since => {
                        let all = watcher.hub.db.sessions_after(since).await.map_err(internal)?;
                        all.into_iter().filter(|s| watcher.hub.sees(&watcher.client, s)).map(|s| s.id).collect()
                    }
                };
                watcher.all(begins_with, since).await?;
                watcher.say(Body::Ready(Ready { mark })).await?;
                loop {
                    match news.recv().await {
                        Ok(news) => watcher.heard(news).await?,
                        Err(RecvError::Lagged(n)) => {
                            tracing::info!(client = %watcher.client, missed = n, "a watcher fell behind");
                            return Err(Some(again("it fell behind: watch again")));
                        }
                        Err(RecvError::Closed) => return Err::<(), Over>(Some(again("the hub is stopping"))),
                    }
                }
            };
            if let Err(Some(e)) = watch.await {
                let _ = watcher.to.send(Err(e)).await;
            }
        })))
    }
}
