//! What there is on this machine and what changes of it.

use std::collections::{HashMap, HashSet};

use saarthi_harness::wire;
use saarthi_proto::control::v2::update::Body;
use saarthi_proto::control::v2::*;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Response, Status};

use super::read::again;
use super::{Answer, Local, Stream_, by_launcher};
use crate::heard::News;

struct Watcher {
    local: Local,
    filter: Filter,
    /// The sessions that its client was told of, as it was told last.
    shown: HashMap<String, Session>,
    to: mpsc::Sender<Result<Update, Status>>,
}

/// The client has gone.
struct Gone;

impl Watcher {
    async fn say(&self, body: Body) -> Result<(), Gone> {
        self.to.send(Ok(Update { body: Some(body) })).await.map_err(|_| Gone)
    }

    async fn session(&mut self, s: Session) -> Result<(), Gone> {
        if self.shown.get(&s.id) != Some(&s) {
            self.shown.insert(s.id.clone(), s.clone());
            self.say(Body::Session(s)).await?;
        }
        Ok(())
    }

    /// Everything there is now.
    async fn all(&mut self, known: HashSet<String>) -> Result<(), Gone> {
        self.say(Body::Node(self.local.node())).await?;
        let mut left = known.clone();
        for s in self.local.sessions().await {
            let began = self.filter.life() != Life::Unspecified || s.state() != State::Ended || known.contains(&s.id);
            if began && self.local.keeps(&self.filter, &s) {
                left.remove(&s.id);
                self.session(s).await?;
            }
        }
        // Of another machine, or of before what this one holds: nothing can be said of them from here.
        for id in left {
            self.say(Body::Left(id)).await?;
        }
        for p in self.local.parts.pending.snapshot().await {
            let request = self.local.request(p).await;
            if self.shown.contains_key(&request.session) {
                self.say(Body::Request(request)).await?;
            }
        }
        self.say(Body::Ready(Ready::default())).await
    }

    /// Says a session anew, by the harness's id, if it is one of those it watches.
    async fn look(&mut self, own: &str) -> Result<bool, Gone> {
        match self.local.session(own).await.filter(|s| self.local.keeps(&self.filter, s)) {
            Some(s) => self.session(s).await.map(|()| true),
            None => Ok(false),
        }
    }

    async fn heard(&mut self, news: News) -> Result<(), Gone> {
        match news {
            News::Session(own) => self.look(&own).await.map(drop),
            News::Request(p) => {
                if self.look(&p.session_id).await? {
                    let request = self.local.request(p).await;
                    self.say(Body::Request(request)).await?;
                }
                Ok(())
            }
            News::Closed { session, closed } => {
                if self.shown.contains_key(&self.local.parts.sessions.outbox().ids().id(&session)) {
                    self.say(Body::Closed(by_launcher(wire::request_closed(&closed)))).await?;
                }
                self.look(&session).await.map(drop)
            }
        }
    }
}

#[tonic::async_trait]
impl watch_server::Watch for Local {
    type WatchStream = Stream_<Update>;

    async fn watch(&self, r: Request<WatchRequest>) -> Answer<Self::WatchStream> {
        let WatchRequest { filter, known, .. } = r.into_inner();
        let filter = filter.unwrap_or_default();
        self.can_judge(&filter)?;
        let (to, updates) = mpsc::channel(64);
        // Before anything is read, so that no change falls between.
        let mut news = self.parts.sessions.outbox().heard().changes();
        let mut watcher = Watcher { local: self.clone(), filter, shown: HashMap::new(), to };
        tokio::spawn(async move {
            if watcher.all(known.into_iter().collect()).await.is_err() {
                return;
            }
            loop {
                let heard = tokio::select! {
                    () = watcher.to.closed() => return,
                    heard = news.recv() => heard,
                };
                let news = match heard {
                    Ok(news) => news,
                    Err(RecvError::Lagged(_)) => {
                        let _ = watcher.to.send(Err(again("it fell behind: watch again"))).await;
                        return;
                    }
                    Err(RecvError::Closed) => return,
                };
                if watcher.heard(news).await.is_err() {
                    return;
                }
            }
        });
        Ok(Response::new(Box::pin(ReceiverStream::new(updates))))
    }
}
