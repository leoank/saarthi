use std::future::IntoFuture;
use std::time::Duration;

use saarthi_proto::control::v2::{Session as Record, *};
use tokio::time::timeout;

use crate::facts::{self, Event, Item, Reason};
use crate::follow::{Read, item};
use crate::hub::{ANSWERS_IN, Pause, Twice};
use crate::start::{Answered, Made, new_id};
use crate::{Failure, Hub, Resume, Start};

/// How long the hub waits before it says that nothing came yet.
const AT_ONCE: Duration = Duration::from_secs(300);

/// A session, and where whoever holds this is in its turns. Each clone has a place of its own, so what waits in one task
/// is not moved on by a prompt from another.
#[derive(Clone)]
pub struct Session {
    pub(crate) hub: Hub,
    id: String,
    at: Option<Cursor>,
    made: Started,
}

/// A turn that is over, or a session that ended with none under way.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub id: String,
    pub end: Reason,
    /// The agent's last words, whole, when it is `Done`.
    pub reply: String,
    /// What the model's API said, when it is an `Error`.
    pub error: String,
    /// How many agents of the session still work: when they are done another turn begins by itself.
    pub agents: u32,
}

/// What [`Session::wait_or_asked`] waited for.
#[allow(clippy::large_enum_variant)] // it is matched on at once
#[derive(Clone, Debug, PartialEq)]
pub enum Waited {
    Turn(Turn),
    /// It waits for a person: decide this, or wait for somebody who does.
    Asked(OpenRequest),
}

impl Session {
    pub(crate) fn new(hub: Hub, id: String, at: Option<Cursor>) -> Self {
        Self { hub, id, at, made: Started::default() }
    }

    pub(crate) fn with(self, made: Started) -> Self {
        Self { hub: self.hub, id: made.session.clone(), at: made.cursor.clone(), made }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The hub it is known by.
    pub fn hub(&self) -> &Hub {
        &self.hub
    }

    /// What a person is to be told of how it was started or gone on with: what a fork left out, or what it has no more.
    pub fn note(&self) -> &str {
        &self.made.note
    }

    /// All that was said of how it was started or gone on with, a fork's memory files among it.
    pub fn made(&self) -> &Started {
        &self.made
    }

    /// Where this is in the session's turns: to be kept, for a program begun anew to wait from by
    /// [`after`](Self::after). None for a session named by its id that nothing was waited for on yet.
    pub fn place(&self) -> Option<&Cursor> {
        self.at.as_ref()
    }

    /// The same session, at a [`place`](Self::place) that was kept.
    pub fn after(self, place: Cursor) -> Self {
        Self { at: Some(place), ..self }
    }

    /// The session as it is now.
    pub async fn get(&self) -> Result<Record, Failure> {
        let ask = GetRequest { session: self.id.clone() };
        let got = self.hub.ask(ask, |c, r| async move { c.sessions().get(r).await }).await?;
        Ok(got.session.unwrap_or_default())
    }

    /// Waits for the next turn to be over: after a start or a prompt the one it began, and else the one after the last that
    /// this was told of. It waits for as long as it takes, whether the hub is there or not; put `tokio::time::timeout`
    /// around it for less, and wait again from the same place.
    ///
    /// A prompt that was queued, or sent to a session at work, comes after the turn under way, whose end is the first.
    pub async fn wait(&mut self) -> Result<Turn, Failure> {
        loop {
            if let Waited::Turn(turn) = self.until(false).await? {
                return Ok(turn);
            }
        }
    }

    /// The same, or until it waits for a person: a call is held, or a question is open. That is told again until it is
    /// decided.
    pub async fn wait_or_asked(&mut self) -> Result<Waited, Failure> {
        self.until(true).await
    }

    async fn until(&mut self, or_request: bool) -> Result<Waited, Failure> {
        let mut pause = Pause::endless();
        loop {
            let ask = WaitRequest {
                session: self.id.clone(),
                after: self.at.clone(),
                timeout_s: Some(AT_ONCE.as_secs() as u32),
                or_request,
            };
            let calls = self.hub.calls()?;
            let got = match timeout(AT_ONCE + ANSWERS_IN, calls.sessions().wait(ask)).await {
                Ok(Ok(got)) => got.into_inner(),
                Ok(Err(e)) => {
                    self.hub.passes(e.into(), &mut pause).await?;
                    continue;
                }
                Err(_) => continue,
            };
            pause.heard();
            self.at = got.cursor;
            match got.what {
                Some(wait_response::What::Turn(t)) => {
                    let ended = t.ended.unwrap_or_default();
                    return Ok(Waited::Turn(Turn {
                        id: t.id,
                        end: ended.reason(),
                        reply: ended.reply,
                        error: ended.error,
                        agents: got.agents,
                    }));
                }
                Some(wait_response::What::Request(r)) => return Ok(Waited::Asked(r)),
                None => {}
            }
        }
    }

    /// Prompts it, when it is awaited. One at work takes it at its next step, unless it is said to be
    /// [`queued`](Prompt::queued) or to come [`after_interrupt`](Prompt::after_interrupt).
    pub fn send(&mut self, text: impl Into<String>) -> Prompt<'_> {
        let ask =
            SendRequest { request_id: new_id(), session: self.id.clone(), text: text.into(), ..Default::default() };
        Prompt { session: self, ask }
    }

    /// Goes on with it after it has ended.
    pub fn resume(&mut self) -> Resume<'_> {
        Resume::new(self)
    }

    /// A new session that begins with what was said in this one.
    pub fn fork(&self) -> Start {
        Start::from(self.hub.clone(), &self.id)
    }

    /// Breaks off what it does.
    pub async fn interrupt(&self) -> Result<(), Failure> {
        let ask = InterruptRequest { session: self.id.clone() };
        self.hub.act(ask, |c, r| async move { c.sessions().interrupt(r).await }).await.map(|_| ())
    }

    /// Ends it.
    pub async fn kill(&self) -> Result<(), Failure> {
        let ask = KillRequest { session: self.id.clone() };
        self.hub.ask(ask, |c, r| async move { c.sessions().kill(r).await }).await.map(|_| ())
    }

    /// Its tasks in the background, each with how it goes on: when it last wrote, and what. A hub before 0.32 has them
    /// without that.
    pub async fn tasks(&self) -> Result<Vec<Task>, Failure> {
        let ask = TasksRequest { session: self.id.clone() };
        match self.hub.ask(ask, |c, r| async move { c.sessions().tasks(r).await }).await {
            Ok(got) => Ok(got.tasks),
            Err(Failure::Outdated { .. }) => Ok(self.get().await?.tasks),
            Err(e) => Err(e),
        }
    }

    /// Which commands it takes, as its agent says them now; none, and why, where nobody can say.
    pub async fn commands(&self) -> Result<CommandsResponse, Failure> {
        let ask = CommandsRequest { session: self.id.clone() };
        match self.hub.ask(ask, |c, r| async move { c.sessions().commands(r).await }).await {
            Err(Failure::Outdated { message }) => Ok(CommandsResponse { unlisted: message, ..Default::default() }),
            got => got,
        }
    }

    /// What it did and does, as the facts that saarthi has of it.
    pub fn events(&self) -> Read<Event> {
        Read::new(self.hub.clone(), &self.id, |e| vec![e])
    }

    /// What was said and done in it, as a person reads it: prompts, answers, calls. One item may come several times,
    /// each time with more: a call, and then what it gave.
    pub fn items(&self) -> Read<Item> {
        Read::new(self.hub.clone(), &self.id, |e| e.facts.into_iter().filter_map(item).collect())
    }

    /// Puts questions to the people who look after this session, when it is awaited. The agent hears nothing of it, and
    /// only the client that launched the session may.
    ///
    /// ```no_run
    /// # use saarthi_client::{Failure, Session, question};
    /// # async fn of(s: Session) -> Result<(), Failure> {
    /// let asked = s.ask([question("Which lesson next?", ["Loops", "Traits"])]).await?;
    /// let next = &asked.answered().await?["Which lesson next?"];
    /// # Ok(())
    /// # }
    /// ```
    pub fn ask(&self, questions: impl IntoIterator<Item = facts::Question>) -> Ask {
        let questions = questions.into_iter().collect();
        let ask = AskRequest { request_id: new_id(), session: self.id.clone(), questions, ..Default::default() };
        Ask { hub: self.hub.clone(), ask }
    }

    /// Answers the question it has open at its terminal, whose request is over.
    pub async fn answer_at_terminal<Q: Into<String>, A: Into<String>>(
        &self,
        answers: impl IntoIterator<Item = (Q, Vec<A>)>,
    ) -> Result<(), Failure> {
        let ask = ResolveRequest {
            which: Some(resolve_request::Which::Session(self.id.clone())),
            decision: Some(crate::hub::answers(answers)),
        };
        self.hub.act(ask, |c, r| async move { c.requests().resolve(r).await }).await.map(|_| ())
    }
}

/// A prompt, sent when it is awaited.
#[must_use = "it is sent when it is awaited"]
pub struct Prompt<'a> {
    session: &'a mut Session,
    ask: SendRequest,
}

/// How a prompt went out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sent {
    /// Its id in the queue, when it waits there.
    pub queued: Option<String>,
    /// For the person, as when they have to approve it at the session's terminal.
    pub note: String,
}

impl Prompt<'_> {
    /// As for [`Start::request_id`].
    pub fn request_id(mut self, id: impl Into<String>) -> Self {
        self.ask.request_id = id.into();
        self
    }

    /// Once the session is idle.
    pub fn queued(mut self) -> Self {
        self.ask.set_when(When::Queued);
        self
    }

    /// In place of what the session does now.
    pub fn after_interrupt(mut self) -> Self {
        self.ask.set_when(When::Interrupt);
        self
    }

    /// A picture beside it.
    pub fn attach(mut self, name: impl Into<String>, data: Vec<u8>) -> Self {
        self.ask.attachments.push(Attachment { name: name.into(), data });
        self
    }
}

impl<'a> IntoFuture for Prompt<'a> {
    type Output = Result<Sent, Failure>;
    type IntoFuture = std::pin::Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let by = Twice::ById(self.ask.request_id.clone());
            let call = self.session.hub.call(by, self.ask, |c, r| async move { c.sessions().send(r).await });
            let sent = call.await?;
            self.session.at = sent.cursor;
            Ok(Sent { queued: Some(sent.queued).filter(|q| !q.is_empty()), note: sent.note })
        })
    }
}

/// Questions to people, put when this is awaited.
#[must_use = "they are put when it is awaited"]
pub struct Ask {
    hub: Hub,
    ask: AskRequest,
}

impl Ask {
    /// As for [`Start::request_id`].
    pub fn request_id(mut self, id: impl Into<String>) -> Self {
        self.ask.request_id = id.into();
        self
    }

    /// How long they stay open, in place of a day.
    pub fn open_for(mut self, time: Duration) -> Self {
        self.ask.open_s = time.as_secs().max(1) as u32;
        self
    }
}

impl IntoFuture for Ask {
    type Output = Result<Asked, Failure>;
    type IntoFuture = Made<Asked>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let Self { hub, ask } = self;
            let now = AskRequest { timeout_s: Some(0), ..ask.clone() };
            let by = Twice::ById(ask.request_id.clone());
            let put = hub.call(by, now, |c, r| async move { c.sessions().ask(r).await }).await?;
            Ok(Asked { hub, ask, id: put.request })
        })
    }
}

/// Questions that are open.
#[derive(Clone)]
pub struct Asked {
    hub: Hub,
    ask: AskRequest,
    id: String,
}

impl Asked {
    /// The request's id, by which a [`Watch`](crate::Watch) tells of it.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Waits for the answers. [`Failure::Closed`] when it is over without any.
    pub async fn answered(&self) -> Result<Answered, Failure> {
        let mut pause = Pause::endless();
        loop {
            let ask = AskRequest { timeout_s: Some(AT_ONCE.as_secs() as u32), ..self.ask.clone() };
            let calls = self.hub.calls()?;
            match timeout(AT_ONCE + ANSWERS_IN, calls.sessions().ask(ask)).await {
                Ok(Ok(got)) => {
                    pause.heard();
                    if let Some(a) = got.into_inner().answers {
                        return Ok(a.answers.into_iter().map(|(q, picks)| (q, picks.values)).collect());
                    }
                }
                Ok(Err(e)) => self.hub.passes(e.into(), &mut pause).await?,
                Err(_) => {}
            }
        }
    }

    /// Takes them back, as when they were answered in the app.
    pub async fn withdraw(&self) -> Result<(), Failure> {
        self.hub.decide(&self.id, resolve_request::Decision::Withdraw(Withdraw {})).await
    }
}
