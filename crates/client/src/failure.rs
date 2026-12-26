use saarthi_proto::control::v2::{State, failure::Why};
use saarthi_proto::event::v2::RequestClosed;
use saarthi_proto::failure::why;
use tonic::{Code, Status};

/// Why a call did not do what it was asked. Its words are for a person, as they are.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Failure {
    /// The policies do not give it to this client: whoever runs the hub changes that, and nothing else does.
    #[error("{message}")]
    Refused { message: String, action: String, resource: String, reason: String },
    /// The session's harness cannot do it, or not for a session started as this one was: do without. `what` is the
    /// field of its `Caps`, or of the request.
    #[error("{message}")]
    Unsupported { message: String, what: String },
    /// The session is not as this needs it. One that is `Ended` can be resumed; one that is `Waiting` has a request to
    /// be answered first, or takes the prompt queued.
    #[error("{message}")]
    WrongState { message: String, is: State },
    /// Somebody has decided the request already, or its time or its session is over: `closed` says which, and who.
    #[error("{message}")]
    Closed { message: String, closed: RequestClosed },
    /// Who could do it is not there: the machine called `node`, or the hub when a machine answers for itself.
    /// Nothing was done, so try later.
    #[error("{message}")]
    Away { message: String, node: String, hub: bool },
    /// The hub was not reached, or did not answer something that changes nothing. Try later.
    #[error("the hub is not reached: {message}")]
    Unreached { message: String },
    /// It was asked for and nobody said what came of it, so **it may have been done**. With a `request_id`, ask for the
    /// same by that id: it is done once. Without, look first.
    #[error("it may have been done: {message}")]
    Unsure { message: String, request_id: Option<String> },
    /// A stream that you opened yourself goes on when it is opened again from where you are. What this library
    /// follows it opens again itself.
    #[error("{message}")]
    Again { message: String },
    /// The hub does not know the token, or none could be read.
    #[error("{message}")]
    Unauthenticated { message: String },
    /// There is no such thing, or none that this client may see.
    #[error("{message}")]
    NotFound { message: String },
    /// A quota of the account is used up: the words say whose, and when it starts anew. Nothing was started.
    #[error("{message}")]
    Spent { message: String, quota: String, until_ms: i64 },
    /// It makes no sense as it was asked.
    #[error("{message}")]
    Invalid { message: String },
    /// The hub and this program do not understand each other: one of them is to be updated, and the words say which.
    #[error("{message}")]
    Outdated { message: String },
    /// Anything else, by its gRPC code.
    #[error("{message}")]
    Other { message: String, code: Code },
}

impl From<Status> for Failure {
    fn from(status: Status) -> Self {
        let message = status.message().to_string();
        match why(&status) {
            Some(Why::Refused(r)) => {
                Self::Refused { message, action: r.action, resource: r.resource, reason: r.reason }
            }
            Some(Why::Unsupported(u)) => Self::Unsupported { message, what: u.what },
            Some(Why::State(s)) => Self::WrongState { message, is: s.is() },
            Some(Why::Closed(closed)) => Self::Closed { message, closed },
            Some(Why::Away(a)) => Self::Away { message, node: a.node, hub: a.hub },
            Some(Why::Unsure(_)) => Self::Unsure { message, request_id: None },
            Some(Why::Again(_)) => Self::Again { message },
            Some(Why::Spent(s)) => Self::Spent { message, quota: s.quota, until_ms: s.until_ms },
            None if never_sent(&status) => Self::Unreached { message: causes(&status) },
            // What came from the hub has no source; what has one, or no reason that the hub gives, happened on the way.
            None if std::error::Error::source(&status).is_some() => {
                Self::Unsure { message: causes(&status), request_id: None }
            }
            None => match status.code() {
                Code::Unavailable | Code::Cancelled | Code::Unknown => Self::Unsure { message, request_id: None },
                Code::Unauthenticated => Self::Unauthenticated { message },
                Code::NotFound => Self::NotFound { message },
                Code::InvalidArgument => Self::Invalid { message },
                Code::Unimplemented => Self::Outdated {
                    message: "the hub is older than this program, and does not have this call: update the hub".into(),
                },
                code => Self::Other { message, code },
            },
        }
    }
}

impl Failure {
    /// The same of something that changes nothing, which nobody asks of whether it was done.
    pub(crate) fn of_reading(self) -> Self {
        match self {
            Self::Unsure { message, .. } => Self::Unreached { message },
            other => other,
        }
    }
}

/// Whether there was no connection to send it on.
fn never_sent(status: &Status) -> bool {
    let mut cause = std::error::Error::source(status);
    while let Some(e) = cause {
        if e.is::<tonic::ConnectError>() {
            return true;
        }
        cause = e.source();
    }
    false
}

/// The words of the innermost cause, which alone say what happened: "Connection refused".
fn causes(status: &Status) -> String {
    let mut last = status.message().to_string();
    let mut cause = std::error::Error::source(status);
    while let Some(e) = cause {
        last = e.to_string();
        cause = e.source();
    }
    last
}

#[cfg(test)]
mod tests {
    use saarthi_proto::control::v2::{Again, Unsure, WrongState};
    use saarthi_proto::failure::fail;

    use super::*;

    #[test]
    fn a_status_becomes_what_a_caller_can_act_on() {
        let ended = Why::State(WrongState { is: State::Ended.into() });
        let message = || "so it is".to_string();
        for (status, is) in [
            (fail(message(), ended), Failure::WrongState { message: message(), is: State::Ended }),
            (fail(message(), Why::Unsure(Unsure {})), Failure::Unsure { message: message(), request_id: None }),
            (fail(message(), Why::Again(Again {})), Failure::Again { message: message() }),
            (Status::not_found(message()), Failure::NotFound { message: message() }),
            // As a hub says it that is stopping, and a proxy whose hub is not there.
            (Status::unavailable(message()), Failure::Unsure { message: message(), request_id: None }),
            (Status::internal(message()), Failure::Other { message: message(), code: Code::Internal }),
        ] {
            assert_eq!(Failure::from(status), is);
        }
        // A connection that broke while the answer was on its way.
        let cut = Status::from_error(Box::new(std::io::Error::other("reset by peer")));
        assert!(matches!(Failure::from(cut), Failure::Unsure { message, .. } if message == "reset by peer"));
    }
}
