//! Why the node did not do what it was asked: words for the person, and for a program which of the failures
//! of control v2 it is (ADR-0103). A plain text is one that has nothing more to say.

use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::control::v2::{Away, Failure, Refused, State, Unsupported, Unsure, WrongState};
use saarthi_proto::event::v2::RequestClosed;
use saarthi_proto::node::v2::CommandResult;
use tonic::Code;

/// Reads as its message.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub message: String,
    pub code: Code,
    pub why: Option<Why>,
}

impl Refusal {
    fn new(message: impl Into<String>, code: Code, why: Option<Why>) -> Self {
        Self { message: message.into(), code, why }
    }

    /// What was asked for makes no sense, whatever the session's state.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(message, Code::InvalidArgument, None)
    }

    /// Whoever asks may not.
    pub fn refused(action: &str, message: impl Into<String>) -> Self {
        let message = message.into();
        let refused = Refused { action: action.into(), reason: message.clone(), ..Default::default() };
        Self::new(message, Code::PermissionDenied, Some(Why::Refused(refused)))
    }

    /// There is no such session, task, shell or request.
    pub fn missing(message: impl Into<String>) -> Self {
        Self::new(message, Code::NotFound, None)
    }

    /// The harness, or a session started like this one, cannot: `what` is the field of `Caps` or of the request.
    pub fn unsupported(what: &str, message: impl Into<String>) -> Self {
        Self::new(message, Code::FailedPrecondition, Some(Why::Unsupported(Unsupported { what: what.into() })))
    }

    pub fn state(is: State, message: impl Into<String>) -> Self {
        Self::new(message, Code::FailedPrecondition, Some(Why::State(WrongState { is: is.into() })))
    }

    /// Somebody has decided the request already, or it is over: who and how.
    pub fn closed(closed: RequestClosed) -> Self {
        let message = if closed.by.is_empty() { "it is closed".into() } else { format!("{} answered it", closed.by) };
        Self::new(message, Code::NotFound, Some(Why::Closed(closed)))
    }

    /// Nothing was done, and later it may be. The hub knows what the machine is called.
    pub fn later(message: impl Into<String>) -> Self {
        Self::new(message, Code::Unavailable, Some(Why::Away(Away::default())))
    }

    /// It may have been done.
    pub fn unsure(message: impl Into<String>) -> Self {
        Self::new(message, Code::DeadlineExceeded, Some(Why::Unsure(Unsure {})))
    }

    /// `result` as one of a command that was not carried out for this.
    pub fn on(self, result: CommandResult) -> CommandResult {
        let failure = self.why.map(|why| Failure { why: Some(why) });
        CommandResult { ok: false, error: self.message, code: self.code as i32, failure, ..result }
    }
}

impl From<String> for Refusal {
    fn from(message: String) -> Self {
        Self::new(message, Code::FailedPrecondition, None)
    }
}

impl From<&str> for Refusal {
    fn from(message: &str) -> Self {
        message.to_string().into()
    }
}

impl std::ops::Deref for Refusal {
    type Target = str;
    fn deref(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
