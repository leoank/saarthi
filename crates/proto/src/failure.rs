//! Why a call of control v2 failed (ADR-0103): a [`Why`] in the details of a gRPC status and out of it
//! again, in the envelope of `google.rpc.Status`, which every gRPC library reads.

use prost::Message;
use tonic::{Code, Status};

use crate::control::v2::{Detail, Details, Failure, failure::Why};
use crate::node::v2::CommandResult;

const TYPE_URL: &str = "type.googleapis.com/saarthi.control.v2.Failure";

/// The status that says `why`, with `message` for the person as it is.
pub fn fail(message: impl Into<String>, why: Why) -> Status {
    let code = match why {
        Why::Refused(_) => Code::PermissionDenied,
        Why::Unsupported(_) | Why::State(_) => Code::FailedPrecondition,
        Why::Away(_) | Why::Again(_) => Code::Unavailable,
        Why::Unsure(_) => Code::DeadlineExceeded,
        Why::Closed(_) => Code::NotFound,
        Why::Spent(_) => Code::ResourceExhausted,
    };
    status(code, message.into(), Failure { why: Some(why) })
}

/// The status of a command that a node did not carry out, as it says itself; `None` for one that it did.
pub fn of(result: &CommandResult) -> Option<Status> {
    if result.ok {
        return None;
    }
    let code = Some(Code::from(result.code)).filter(|c| *c != Code::Ok).unwrap_or(Code::FailedPrecondition);
    Some(match &result.failure {
        Some(failure) => status(code, result.error.clone(), failure.clone()),
        None => Status::new(code, result.error.clone()),
    })
}

fn status(code: Code, message: String, failure: Failure) -> Status {
    let detail = Detail { type_url: TYPE_URL.into(), value: failure.encode_to_vec() };
    let details = Details { code: code as i32, message: message.clone(), details: vec![detail] };
    Status::with_details(code, message, details.encode_to_vec().into())
}

/// A status as bytes, to be kept; [`unpack`] makes it again.
pub fn pack(status: &Status) -> Vec<u8> {
    match status.details() {
        [] => Details { code: status.code() as i32, message: status.message().into(), details: vec![] }.encode_to_vec(),
        details => details.to_vec(),
    }
}

pub fn unpack(bytes: &[u8]) -> Status {
    let details = Details::decode(bytes).unwrap_or_default();
    let (code, message) = (Code::from(details.code), details.message.clone());
    match details.details.is_empty() {
        true => Status::new(code, message),
        false => Status::with_details(code, message, details.encode_to_vec().into()),
    }
}

/// What a status says of why; `None` when it has nothing to add to its code.
pub fn why(status: &Status) -> Option<Why> {
    let details = Details::decode(status.details()).ok()?.details;
    let ours = details.into_iter().find(|d| d.type_url == TYPE_URL)?;
    Failure::decode(ours.value.as_slice()).ok()?.why
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::v2::{Again, State, Unsure, WrongState};

    #[test]
    fn a_status_carries_why_through_its_headers() {
        let ended = Why::State(WrongState { is: State::Ended.into() });
        for (why_, code) in [
            (ended, Code::FailedPrecondition),
            (Why::Again(Again {}), Code::Unavailable),
            (Why::Unsure(Unsure {}), Code::DeadlineExceeded),
        ] {
            let sent = fail("it has ended", why_.clone()).into_http::<()>();
            let got = Status::from_header_map(sent.headers()).unwrap();
            assert_eq!((got.code(), got.message(), why(&got)), (code, "it has ended", Some(why_)));
        }
    }

    #[test]
    fn a_status_is_kept_as_it_was() {
        for was in [fail("it may have been done", Why::Unsure(Unsure {})), Status::not_found("no such session")] {
            let is = unpack(&pack(&was));
            assert_eq!((is.code(), is.message(), why(&is)), (was.code(), was.message(), why(&was)));
        }
    }

    #[test]
    fn a_status_without_one_or_with_anothers_details_has_no_why() {
        assert_eq!(why(&Status::not_found("no such session")), None);
        assert_eq!(why(&Status::with_details(Code::Internal, "", vec![0xff, 0xff].into())), None);
        let theirs = Detail { type_url: "type.googleapis.com/google.rpc.RetryInfo".into(), value: vec![] };
        let theirs = Details { details: vec![theirs], ..Default::default() };
        assert_eq!(why(&Status::with_details(Code::Internal, "", theirs.encode_to_vec().into())), None);
    }
}
