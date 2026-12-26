use std::collections::HashMap;
use std::future::{Future, IntoFuture};
use std::pin::Pin;

use saarthi_proto::control::v2::*;
use tonic::{Response, Status};

use crate::hub::{Calls, Twice};
use crate::{Failure, Hub, Session};

/// What an awaited builder is.
pub(crate) type Made<T> = Pin<Box<dyn Future<Output = Result<T, Failure>> + Send>>;

/// An id for one call, that no other has: for a `request_id` that is kept, to make the same call again later.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Where a session starts: a machine by its name or id, and a directory there, under one of those that it allows.
#[derive(Clone, Debug, Default)]
pub struct On {
    node: String,
    cwd: String,
}

impl On {
    pub fn node(node: impl Into<String>) -> Self {
        Self { node: node.into(), ..Default::default() }
    }

    pub fn dir(self, cwd: impl Into<String>) -> Self {
        Self { cwd: cwd.into(), ..self }
    }
}

/// A start, made when it is awaited. What is not said is the usual: the machine's account, the account's model.
///
/// ```no_run
/// # use saarthi_client::{Failure, Hub, On};
/// # async fn of(hub: Hub) -> Result<(), Failure> {
/// // By the job's own number, so that this program, begun again, finds the session that it started.
/// let start = hub.start(On::node("ghost001").dir("/srv/reports/1234")).create().request_id("job-1234");
/// let mut s = start.prompt("Summarise yesterday's failures").mode("plan").label("job", "1234").await?;
/// println!("{}", s.wait().await?.reply);
/// # Ok(())
/// # }
/// ```
#[must_use = "it starts when it is awaited"]
pub struct Start {
    hub: Hub,
    ask: StartRequest,
}

impl Start {
    pub(crate) fn new(hub: Hub, on: On) -> Self {
        let ask = StartRequest { request_id: new_id(), node: on.node, cwd: on.cwd, ..Default::default() };
        Self { hub, ask }
    }

    /// A fork of a session: everything that is not said is its parent's.
    pub(crate) fn from(hub: Hub, session: &str) -> Self {
        let from = Some(From { session: session.into(), ..Default::default() });
        Self { hub, ask: StartRequest { request_id: new_id(), from, ..Default::default() } }
    }

    /// The id by which it is started once, for a day, in place of a random one: asked for again by the same, also by
    /// this program begun anew, it is the same session.
    pub fn request_id(mut self, id: impl Into<String>) -> Self {
        self.ask.request_id = id.into();
        self
    }

    /// What it begins with; without one it waits for a prompt.
    pub fn prompt(mut self, text: impl Into<String>) -> Self {
        self.ask.prompt = text.into();
        self
    }

    /// Makes the directory if it is not there.
    pub fn create(mut self) -> Self {
        self.ask.create = true;
        self
    }

    /// A label, to find it by.
    pub fn label(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.ask.labels.insert(key.into(), value.into());
        self
    }

    /// The same of several.
    pub fn labels<K: Into<String>, V: Into<String>>(mut self, all: impl IntoIterator<Item = (K, V)>) -> Self {
        self.ask.labels.extend(all.into_iter().map(|(k, v)| (k.into(), v.into())));
        self
    }

    /// The account it runs under; `local` is the machine's own.
    pub fn account(mut self, name: impl Into<String>) -> Self {
        self.ask.account = name.into();
        self
    }

    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.ask.model = model.into();
        self
    }

    /// The permission mode, one of `Harness.modes`.
    pub fn mode(mut self, mode: impl Into<String>) -> Self {
        self.ask.mode = mode.into();
        self
    }

    /// A launch profile of the machine's, or `host`.
    pub fn profile(mut self, name: impl Into<String>) -> Self {
        self.ask.profile = name.into();
        self
    }

    pub fn harness(mut self, name: impl Into<String>) -> Self {
        self.ask.harness = name.into();
        self
    }

    /// What it is told beside its person's settings and held to, by whoever goes on with it too.
    pub fn bounds(mut self, bounds: Bounds) -> Self {
        self.ask.bounds = Some(bounds);
        self
    }

    /// What it is lent. That is kept nowhere, and is given again to a [`Resume`].
    pub fn extras(mut self, extras: Extras) -> Self {
        self.ask.extras = Some(extras);
        self
    }

    /// For a fork: up to this item, it included, and not up to the end of the last finished turn.
    pub fn at(mut self, item: impl Into<String>) -> Self {
        self.ask.from.get_or_insert_default().at = item.into();
        self
    }

    /// For a fork: the project's memory stays behind.
    pub fn skip_memory(mut self) -> Self {
        self.ask.from.get_or_insert_default().skip_memory = true;
        self
    }

    /// For a fork: somewhere else than its parent.
    pub fn on(mut self, on: On) -> Self {
        (self.ask.node, self.ask.cwd) = (on.node, on.cwd);
        self
    }
}

impl IntoFuture for Start {
    type Output = Result<Session, Failure>;
    type IntoFuture = Made<Session>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let id = self.ask.request_id.clone();
            let made = begun(&self.hub, id, self.ask, |c, r| async move { c.sessions().start(r).await }).await?;
            Ok(Session::new(self.hub, String::new(), None).with(made))
        })
    }
}

/// Going on with a session that has ended, when it is awaited. The handle it was asked on is then for what it became:
/// where the harness cannot go on with the same, a fork of another id.
#[must_use = "it is gone on with when it is awaited"]
pub struct Resume<'a> {
    session: &'a mut Session,
    ask: ResumeRequest,
}

impl<'a> Resume<'a> {
    pub(crate) fn new(session: &'a mut Session) -> Self {
        let ask = ResumeRequest { request_id: new_id(), session: session.id().into(), ..Default::default() };
        Self { session, ask }
    }

    /// As for [`Start::request_id`].
    pub fn request_id(mut self, id: impl Into<String>) -> Self {
        self.ask.request_id = id.into();
        self
    }

    pub fn prompt(mut self, text: impl Into<String>) -> Self {
        self.ask.prompt = text.into();
        self
    }

    /// Another account than it last ran under.
    pub fn account(mut self, name: impl Into<String>) -> Self {
        self.ask.account = name.into();
        self
    }

    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.ask.model = model.into();
        self
    }

    /// What it was lent at its start, as that was not kept.
    pub fn extras(mut self, extras: Extras) -> Self {
        self.ask.extras = Some(extras);
        self
    }
}

impl<'a> IntoFuture for Resume<'a> {
    type Output = Result<(), Failure>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let id = self.ask.request_id.clone();
            let resume = |c: Calls, r| async move { c.sessions().resume(r).await };
            let made = begun(&self.session.hub, id, self.ask, resume).await?;
            *self.session = self.session.clone().with(made);
            Ok(())
        })
    }
}

/// Makes a call that begins something until its machine has done it, however long that takes.
async fn begun<R: Clone, F>(hub: &Hub, id: String, ask: R, call: impl Fn(Calls, R) -> F) -> Result<Started, Failure>
where
    F: Future<Output = Result<Response<Started>, Status>>,
{
    loop {
        let made = hub.call(Twice::ById(id.clone()), ask.clone(), &call).await?;
        if !made.starting {
            return Ok(made);
        }
    }
}

/// A question to put to people with [`Session::ask`], of which one option is chosen.
pub fn question(
    text: impl Into<String>,
    options: impl IntoIterator<Item = impl Into<String>>,
) -> crate::facts::Question {
    let option = |label: _| crate::facts::Option { label, ..Default::default() };
    let options = options.into_iter().map(Into::into).map(option).collect();
    crate::facts::Question { text: text.into(), options, ..Default::default() }
}

/// What was answered, by the text of each question.
pub type Answered = HashMap<String, Vec<String>>;
