//! Whether a session's model answers, by what its stream says: a request that nobody answers looks, from outside, like one at work
//! ([[RUN-20261228-006wpr]]). Of a session that the node drives; one at a terminal is seen by whoever sits there.

use std::time::Duration;

use saarthi_harness::Answering;
use saarthi_harness::wire::shortly;
use saarthi_proto::event::v2::{Fact, State, Unanswered, fact::Body};
use tokio::time::Instant;

use crate::outbox::now_ms;

/// After how long it is said ([[EXP-20261228-0230a4]]).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Of a request that failed and is tried again.
    pub failed: Duration,
    /// Of one of which nothing came. A model of one's own may read a long prompt for a minute and more, and says nothing meanwhile.
    pub nothing: Duration,
    /// Of one that began to answer: a thought may take minutes, and not every provider shows that there is one.
    pub begun: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        let secs = Duration::from_secs;
        Self { failed: secs(60), nothing: secs(120), begun: secs(300) }
    }
}

/// Since when nothing came, for as long as it is the model's turn.
struct Quiet {
    since: Instant,
    since_ms: i64,
    begun: bool,
    why: String,
}

pub struct Watch {
    limits: Limits,
    quiet: Option<Quiet>,
    /// What was said last, while it is so.
    said: Option<Unanswered>,
    /// The request waits at the hub for its turn at a quota, and the model has not been asked.
    held: bool,
}

fn fact(is: Unanswered) -> Fact {
    Fact { body: Some(Body::State(State { unanswered: Some(is), ..Default::default() })) }
}

/// That there is nothing of the kind, for a session that goes on after an end that nobody told.
pub fn none() -> Fact {
    fact(Unanswered::default())
}

impl Watch {
    pub fn new(limits: Limits) -> Self {
        Self { limits, quiet: None, said: None, held: false }
    }

    /// Takes what the stream says, and gives what is to be told of it: that it is over.
    pub fn hears(&mut self, is: Answering) -> Option<Fact> {
        let anew = |begun| Quiet { since: Instant::now(), since_ms: now_ms(), begun, why: String::new() };
        match is {
            // Asked again after a failure, it goes on from the first time.
            Answering::Asked => {
                self.quiet.get_or_insert_with(|| anew(false));
                return None;
            }
            Answering::Refused(why) => {
                // While a tool runs it is an agent's request, and the session itself waits for that agent.
                if let Some(quiet) = &mut self.quiet {
                    (quiet.why, quiet.begun) = (shortly(&why), false);
                }
                return None;
            }
            Answering::Heard => self.quiet = Some(anew(true)),
            Answering::Rests => self.quiet = None,
        }
        self.said.take().map(|_| none())
    }

    /// Takes that the request waits at the hub, or goes on from there: the model has as long as it ever has from then on. Gives
    /// what is to be told.
    pub fn holds(&mut self, held: bool) -> Option<Fact> {
        self.held = held;
        if let Some(quiet) = &mut self.quiet {
            *quiet = Quiet { since: Instant::now(), since_ms: now_ms(), begun: false, why: String::new() };
        }
        self.said.take().map(|_| none())
    }

    /// Waits until there is something to say, and gives it: nothing for as long as the model answers, or has nothing to.
    pub async fn due(&mut self) -> Fact {
        let news =
            self.quiet.as_ref().filter(|_| !self.held).map(|q| Unanswered { since_ms: q.since_ms, why: q.why.clone() });
        let (Some(quiet), Some(news)) = (&self.quiet, news.filter(|n| self.said.as_ref() != Some(n))) else {
            return std::future::pending().await;
        };
        let after = match quiet {
            Quiet { why, .. } if !why.is_empty() => self.limits.failed,
            Quiet { begun: true, .. } => self.limits.begun,
            _ => self.limits.nothing,
        };
        tokio::time::sleep_until(quiet.since + after).await;
        self.said = Some(news.clone());
        fact(news)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unanswered(f: Fact) -> Unanswered {
        let Some(Body::State(State { unanswered: Some(u), .. })) = f.body else { panic!("{f:?}") };
        u
    }

    /// What comes within so many seconds, and after how many.
    async fn within(w: &mut Watch, secs: u64) -> Option<(u64, String)> {
        let start = Instant::now();
        let due = tokio::time::timeout(Duration::from_secs(secs), w.due()).await.ok()?;
        Some((start.elapsed().as_secs(), unanswered(due).why))
    }

    #[tokio::test(start_paused = true)]
    async fn silence_is_said_once_and_taken_back_by_the_first_word() {
        let mut w = Watch::new(Limits::default());
        assert_eq!(within(&mut w, 9999).await, None, "nothing was asked");
        assert_eq!(w.hears(Answering::Asked), None);
        assert_eq!(within(&mut w, 9999).await, Some((120, String::new())));
        assert_eq!(within(&mut w, 9999).await, None, "and once");
        assert_eq!(w.hears(Answering::Heard).map(unanswered), Some(Unanswered::default()));
        // Words that come keep it quiet, and one that began is waited for longer.
        for _ in 0..10 {
            assert_eq!(within(&mut w, 200).await, None);
            assert_eq!(w.hears(Answering::Heard), None);
        }
        assert_eq!(within(&mut w, 9999).await, Some((300, String::new())));
        assert!(w.hears(Answering::Rests).is_some());
        assert_eq!(within(&mut w, 9999).await, None, "a tool runs, or a person is asked");
        assert_eq!(w.hears(Answering::Rests), None);
        w.hears(Answering::Refused("429: an agent's".into()));
        assert_eq!(within(&mut w, 9999).await, None, "nor is it the session's when an agent's request fails");
    }

    #[tokio::test(start_paused = true)]
    async fn a_wait_for_a_turn_at_a_quota_is_not_the_models() {
        let mut w = Watch::new(Limits::default());
        w.hears(Answering::Asked);
        assert_eq!(within(&mut w, 100).await, None);
        assert_eq!(w.holds(true), None);
        assert_eq!(within(&mut w, 9999).await, None, "it was not asked yet");
        assert_eq!(w.holds(false), None);
        assert_eq!(within(&mut w, 9999).await, Some((120, String::new())), "and is asked from now on");
        assert_eq!(w.holds(true).map(unanswered), Some(Unanswered::default()), "what was said is taken back");
        w.hears(Answering::Rests);
        w.holds(false);
        assert_eq!(within(&mut w, 9999).await, None);
    }

    #[tokio::test(start_paused = true)]
    async fn one_that_fails_and_is_tried_again_says_why_a_minute_after_it_was_asked() {
        let mut w = Watch::new(Limits::default());
        w.hears(Answering::Asked);
        for _ in 0..4 {
            tokio::time::sleep(Duration::from_secs(10)).await;
            assert_eq!(w.hears(Answering::Refused(r#"429: {"message":"slow down"}"#.into())), None);
            w.hears(Answering::Asked);
        }
        assert_eq!(within(&mut w, 9999).await, Some((20, "429: slow down".into())));
        w.hears(Answering::Refused("the connection broke".into()));
        assert_eq!(within(&mut w, 9999).await, Some((0, "the connection broke".into())), "another reason is news");
        assert_eq!(w.hears(Answering::Heard).map(unanswered), Some(Unanswered::default()));
    }
}
