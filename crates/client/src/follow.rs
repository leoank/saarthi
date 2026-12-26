use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};

use saarthi_proto::control::v2::{Cursor, EventsRequest};
use tokio::sync::mpsc;
use tokio_stream::Stream;

use crate::facts::{Before, Event, Fact, Item, fact::Body};
use crate::hub::Pause;
use crate::{Failure, Hub};

/// How much of what was read waits for whoever follows.
const READ_AHEAD: usize = 64;

pub(crate) fn item(fact: Fact) -> Option<Item> {
    match fact.body {
        Some(Body::Item(item)) => Some(item),
        _ => None,
    }
}

fn before(e: &Event) -> Option<&Before> {
    match e.facts.first()?.body.as_ref()? {
        Body::Before(b) => Some(b),
        _ => None,
    }
}

/// Which part of a session is read, and as what: then [`all`](Self::all) that is recorded, or [`follow`](Self::follow).
///
/// ```no_run
/// # use saarthi_client::{Failure, Session, facts::Role};
/// # async fn of(s: Session) -> Result<(), Failure> {
/// let mut items = s.items().last(20).follow();
/// while let Some(item) = items.next().await {
///     let item = item?;
///     if item.role() == Role::Assistant {
///         println!("{}", item.text);
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[must_use = "say `all` or `follow`"]
pub struct Read<T> {
    hub: Hub,
    ask: EventsRequest,
    of: fn(Event) -> Vec<T>,
    beginnings: bool,
}

impl<T> Read<T> {
    pub(crate) fn new(hub: Hub, session: &str, of: fn(Event) -> Vec<T>) -> Self {
        Self { hub, ask: EventsRequest { session: session.into(), ..Default::default() }, of, beginnings: false }
    }

    /// Also the hub's own first event each time that it goes on from where one was: what stood there, as the usage so far
    /// and the queue. Nothing is to be dropped for it: it has the `reading` of the one before.
    pub fn beginnings(mut self) -> Self {
        self.beginnings = true;
        self
    }

    /// Only what the last so many lines of the harness's say.
    pub fn last(mut self, lines: u32) -> Self {
        self.ask.tail = lines;
        self
    }

    /// Only what comes after a [`place`](Follow::place).
    pub fn after(mut self, place: Cursor) -> Self {
        self.ask.after = Some(place);
        self
    }

    /// Only what is before a [`place`](Follow::place), for a page further back.
    pub fn before(mut self, place: Cursor) -> Self {
        self.ask.before = Some(place);
        self
    }

    /// The own conversation of an agent within the session, by its id.
    pub fn agent(mut self, id: impl Into<String>) -> Self {
        self.ask.agent = id.into();
        self
    }

    /// What is recorded of it now.
    pub async fn all(self) -> Result<Vec<T>, Failure> {
        let mut read = self.begin(false);
        let mut all = Vec::new();
        while let Some(next) = read.rx.recv().await {
            let e = next?.0;
            // Begun again elsewhere, what was read of it is there once more.
            if before(&e).is_some() {
                all.clear();
            }
            all.extend((read.of)(e));
        }
        Ok(all)
    }

    /// That, and then what comes, for as long as it is held.
    pub fn follow(self) -> Follow<T> {
        self.begin(true)
    }

    fn begin(self, follow: bool) -> Follow<T> {
        let (tx, rx) = mpsc::channel(READ_AHEAD);
        let ask = EventsRequest { follow, ..self.ask };
        let place = ask.after.clone().unwrap_or_default();
        tokio::spawn(async move {
            let over = tx.clone();
            tokio::select! {
                () = over.closed() => {}
                done = read(self.hub, ask, self.beginnings, tx) => if let Err(e) = done {
                    let _ = over.send(Err(e)).await;
                },
            }
        });
        Follow { rx, of: self.of, ready: VecDeque::new(), place }
    }
}

/// Sends the session's events until it has all, or for good, whatever happens to the connection.
async fn read(hub: Hub, mut ask: EventsRequest, beginnings: bool, tx: mpsc::Sender<Told>) -> Result<(), Failure> {
    let mut pause = if ask.follow { Pause::endless() } else { hub.pause() };
    loop {
        let failure = match on(&hub, &mut ask, beginnings, &tx, &mut pause).await {
            Ok(()) if !ask.follow => return Ok(()),
            Ok(()) => Failure::Again { message: "the hub closed the stream".into() },
            Err(e) => e,
        };
        hub.passes(failure, &mut pause).await?;
    }
}

type Told = Result<(Event, Cursor), Failure>;

/// One stream of them, from where `ask` is, which moves on with it.
async fn on(
    hub: &Hub,
    ask: &mut EventsRequest,
    beginnings: bool,
    tx: &mpsc::Sender<Told>,
    pause: &mut Pause,
) -> Result<(), Failure> {
    let mut events = hub.calls()?.sessions().events(ask.clone()).await?.into_inner();
    let mut first = true;
    while let Some(e) = events.message().await? {
        pause.heard();
        let mut at = ask.after.take().unwrap_or_default();
        if std::mem::take(&mut first) {
            let reading = before(&e).map_or(0, |b| b.reading);
            let goes_on = (at.seq > 0 && (e.seq, reading) == (at.seq, at.reading))
                || (!at.record.is_empty() && e.from_record == at.record);
            if goes_on {
                at.reading = reading;
                ask.after = Some(at.clone());
                if beginnings && tx.send(Ok((e, at))).await.is_err() {
                    break;
                }
                continue;
            }
            // It begins elsewhere: at first, or as what it held says something else now.
            at = Cursor { reading, ..Default::default() };
        }
        if e.seq > 0 {
            at.seq = e.seq;
        }
        if !e.from_record.is_empty() {
            at.record.clone_from(&e.from_record);
        }
        ask.after = Some(at.clone());
        // Whoever followed has gone.
        if tx.send(Ok((e, at))).await.is_err() {
            break;
        }
    }
    Ok(())
}

/// What a session does as it comes. It ends with a failure when it cannot go on: the session is deleted, or this client may
/// not read it any more. It does not end with the session, which may be gone on with.
///
/// Of the [events](crate::Session::events) the first says where it begins, with a [`Before`]. Another in the midst says that
/// the hub reads what came before it in another way now: drop that, as it all comes anew. [Items](crate::Session::items) that
/// come again replace what they said.
pub struct Follow<T> {
    rx: mpsc::Receiver<Told>,
    of: fn(Event) -> Vec<T>,
    ready: VecDeque<(T, Cursor)>,
    place: Cursor,
}

impl<T> Follow<T> {
    /// The next, when it comes. Dropped before that, it loses nothing.
    pub async fn next(&mut self) -> Option<Result<T, Failure>> {
        std::future::poll_fn(|cx| self.poll(cx)).await
    }

    /// Where whoever reads this is, after the last that it was given: [`Read::after`] goes on from there, in this program or
    /// begun anew.
    pub fn place(&self) -> &Cursor {
        &self.place
    }

    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<T, Failure>>> {
        loop {
            if let Some((next, place)) = self.ready.pop_front() {
                self.place = place;
                return Poll::Ready(Some(Ok(next)));
            }
            match std::task::ready!(self.rx.poll_recv(cx)) {
                Some(Ok((e, place))) => self.ready.extend((self.of)(e).into_iter().map(|t| (t, place.clone()))),
                Some(Err(e)) => return Poll::Ready(Some(Err(e))),
                None => return Poll::Ready(None),
            }
        }
    }
}

impl<T: Unpin> Stream for Follow<T> {
    type Item = Result<T, Failure>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.get_mut().poll(cx)
    }
}
