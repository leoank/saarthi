//! A `Failure` in a gRPC status and out of it again, in the envelope every gRPC library knows. What C2
//! puts into `crates/proto` for the hub, the node and the client alike.

use prost::Message;
use saarthi_proto::control::v2::{Detail, Details, Failure, failure::Why};
use tonic::{Code, Status};

const NAME: &str = "type.googleapis.com/saarthi.control.v2.Failure";

pub fn fail(message: impl Into<String>, why: Why) -> Status {
    let code = match why {
        Why::Refused(_) => Code::PermissionDenied,
        Why::Unsupported(_) | Why::State(_) => Code::FailedPrecondition,
        Why::Away(_) | Why::Again(_) => Code::Unavailable,
        Why::Unsure(_) => Code::DeadlineExceeded,
        Why::Closed(_) => Code::NotFound,
    };
    let message = message.into();
    let detail = Detail { type_url: NAME.into(), value: Failure { why: Some(why) }.encode_to_vec() };
    let details = Details { code: code as i32, message: message.clone(), details: vec![detail] };
    Status::with_details(code, message, details.encode_to_vec().into())
}

pub fn why(status: &Status) -> Option<Why> {
    let details = Details::decode(status.details()).ok()?.details;
    let of_ours = details.into_iter().find(|d| d.type_url == NAME)?;
    Failure::decode(of_ours.value.as_slice()).ok()?.why
}
