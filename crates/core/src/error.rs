//! Why something could not be done, as the clients take it.

use saarthi_proto::control::v1::*;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    /// The hub could not be reached or the connection broke.
    #[error("{reason}")]
    Connection { reason: String },
    /// The hub turned the request away: a wrong token, an unknown request, a node offline.
    #[error("{reason}")]
    Hub { reason: String },
    /// The node refused the command, with its reason, shown to the person as is.
    #[error("{reason}")]
    Refused { reason: String },
}

impl From<tonic::Status> for CoreError {
    fn from(s: tonic::Status) -> Self {
        match s.code() {
            tonic::Code::Unavailable | tonic::Code::Unknown => {
                CoreError::Connection { reason: s.message().to_string() }
            }
            // An older hub answers a call it lacks with no message at all.
            tonic::Code::Unimplemented => CoreError::Hub {
                reason: "the hub is older than this app and cannot do this yet; update the hub".into(),
            },
            _ => CoreError::Hub { reason: s.message().to_string() },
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

pub(super) fn outcome(r: CommandResponse) -> Result<String, CoreError> {
    if r.ok { Ok(r.note) } else { Err(CoreError::Refused { reason: r.error }) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_an_older_hub_lacks_says_so_instead_of_nothing() {
        let e = CoreError::from(tonic::Status::unimplemented(""));
        assert!(matches!(&e, CoreError::Hub { reason } if reason.contains("older than this app")), "{e:?}");
    }
}
