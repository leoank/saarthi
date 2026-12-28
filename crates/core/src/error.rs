//! Why something could not be done, as the clients take it.

use saarthi_client::Failure;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    /// The hub could not be reached or the connection broke. Nothing was done.
    #[error("the hub is not reached: {reason}")]
    Connection { reason: String },
    /// It was asked for and nobody said what came of it: it may have been done.
    #[error("{reason}")]
    Unsure { reason: String },
    /// The hub or the node turned it away, with words for the person, shown as they are.
    #[error("{reason}")]
    Hub { reason: String },
}

impl From<Failure> for CoreError {
    fn from(f: Failure) -> Self {
        match f {
            Failure::Unreached { message } | Failure::Again { message } => CoreError::Connection { reason: message },
            Failure::Unsure { message, .. } => CoreError::Unsure { reason: message },
            other => CoreError::Hub { reason: other.to_string() },
        }
    }
}

impl From<tonic::Status> for CoreError {
    fn from(s: tonic::Status) -> Self {
        Failure::from(s).into()
    }
}

impl CoreError {
    /// Of the first call on a connection, which a hub before 0.30 does not know.
    pub(super) fn at_first(f: Failure) -> Self {
        match f {
            Failure::Outdated { message } if message.starts_with("the hub is older") => CoreError::Hub {
                reason: format!(
                    "this hub is older than 0.30, and saarthi {} speaks to none of those: update the hub",
                    env!("CARGO_PKG_VERSION")
                ),
            },
            // Asked who it is, a hub changes nothing.
            Failure::Unsure { message, .. } => CoreError::Connection { reason: message },
            other => other.into(),
        }
    }
}

/// An error with its causes, which a transport error keeps out of its own message.
pub(super) fn error_chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut cause = e.source();
    while let Some(c) = cause {
        out.push_str(": ");
        out.push_str(&c.to_string());
        cause = c.source();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hub_that_does_not_know_the_first_call_is_said_to_be_too_old() {
        let e = CoreError::at_first(tonic::Status::unimplemented("").into());
        assert!(matches!(&e, CoreError::Hub { reason } if reason.contains("older than 0.30")), "{e:?}");
        // Why a token is none reaches whoever typed it in the hub's own words.
        let e = CoreError::at_first(tonic::Status::unauthenticated("this is an invite's code").into());
        assert_eq!(e.to_string(), "this is an invite's code");
        let e = CoreError::from(tonic::Status::unimplemented(""));
        assert!(matches!(&e, CoreError::Hub { reason } if reason.contains("older than this program")), "{e:?}");
    }
}
