//! A call that does two things is asked for both: who may not prompt a session gets no words to it by way of an interrupt, a
//! resume or a prompt that waits.

mod common;

use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::{self, CommandResponse};
use saarthi_proto::control::v2;

fn phone<T>(body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-phone".parse().unwrap());
    r
}

#[tokio::test(flavor = "multi_thread")]
async fn who_may_not_prompt_does_not_by_another_call() {
    let fleet = common::Fleet::start().await;
    let owner = fleet.client();
    let text = r#"forbid (principal == Saarthi::Client::"phone", action == Saarthi::Action::"Prompt", resource);"#;
    let r = v2::SetPolicyRequest { id: "no-prompt".into(), text: text.into() };
    owner.ask(r, |c, r| async move { c.admin().set_policy(r).await }).await.unwrap();
    let s = fleet.starts("begin").await.unwrap();
    let is = common::until(&s, |s| !s.harness_session.is_empty() && s.last_turn.is_some()).await;
    let (node_id, session_id) = (is.node.clone(), is.id.clone());
    let mut c = ControlServiceClient::connect(format!("http://{}", fleet.addr)).await.unwrap();
    let phones = saarthi_client::Hub::at(&format!("http://{}", fleet.addr), "t-phone").unwrap();
    let refused = |r: Result<tonic::Response<CommandResponse>, tonic::Status>, what: &str| {
        let e = r.expect_err(what);
        assert!(e.code() == tonic::Code::PermissionDenied && e.message().contains("Prompt"), "{what}: {e:?}");
    };

    let r = v1::PromptRequest {
        node_id: node_id.clone(),
        session_id: session_id.clone(),
        text: "FORBIDDEN".into(),
        ..Default::default()
    };
    refused(c.prompt(phone(r)).await, "a prompt");
    let interrupt = |then_prompt: Option<String>| {
        phone(v1::InterruptRequest { node_id: node_id.clone(), session_id: session_id.clone(), then_prompt })
    };
    refused(c.interrupt(interrupt(Some("FORBIDDEN".into()))).await, "an interrupt with one");
    assert!(c.interrupt(interrupt(None)).await.is_ok(), "and without");
    let unqueue = |send: bool| {
        let (node_id, session_id) = (node_id.clone(), session_id.clone());
        phone(v1::UnqueueRequest { node_id, session_id, queued_id: "q".into(), send })
    };
    refused(c.unqueue(unqueue(true)).await, "one that waits, sent now");
    assert!(c.unqueue(unqueue(false)).await.is_ok(), "and taken back");

    s.kill().await.unwrap();
    common::until(&s, |s| s.ended_ms > 0).await;
    let resume = |prompt: &str| {
        let (node_id, session_id) = (node_id.clone(), session_id.clone());
        phone(v1::ResumeRequest { node_id, session_id, prompt: prompt.into(), ..Default::default() })
    };
    refused(c.resume(resume("FORBIDDEN")).await, "a resume with one");
    let r = v2::ResumeRequest { session: is.id.clone(), prompt: "FORBIDDEN".into(), ..Default::default() };
    let e = phones.ask(r, |c, r| async move { c.sessions().resume(r).await }).await.unwrap_err();
    assert!(e.to_string().contains("not allowed: Prompt"), "{e}");
    let r = c.resume(resume("")).await.unwrap().into_inner();
    assert!(r.ok, "and without: {}", r.error);
    assert!(!fleet.log().contains("FORBIDDEN"), "{}", fleet.log());
    fleet.stop().await;
}
