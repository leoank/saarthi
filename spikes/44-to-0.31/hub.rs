//! A hub of the release that this is built in, as its `main` makes it, but for whom it sends the sessions' requests to: the
//! stand-in for the Claude API that `UPSTREAM` names, which no flag can. Built as a test of `crates/hub`, by build.sh.
use saarthi_hub::{accounts::Accounts, config::Config, node_service::Hub, people::SecretsKey, tokens::Tokens};

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn rehearse() {
    tracing_subscriber::fmt().with_ansi(false).init();
    let of = |name: &str| std::env::var(name).unwrap();
    let read = |name: &str| std::fs::read_to_string(of(name)).unwrap();
    let origin = saarthi_hub::admin::origin(&of("ORIGIN")).unwrap();
    let mut cfg = Config::new(of("DB").into(), Tokens::parse(&read("NODES")).unwrap(), Tokens::parse(&read("CLIENTS")).unwrap());
    cfg.accounts = Accounts::parse(&read("ACCOUNTS")).unwrap();
    cfg.upstream = of("UPSTREAM");
    cfg.admin_origin = Some(origin.clone());
    cfg.secrets_key = Some(SecretsKey::parse(&"7".repeat(64)).unwrap());
    let hub = Hub::build(cfg).await.unwrap();
    let page = saarthi_hub::admin::Admin::new(hub.clone(), &origin).unwrap();
    let at = tokio::net::TcpListener::bind(of("PAGE")).await.unwrap();
    tokio::spawn(async move { saarthi_hub::admin::serve(at, page, None).await.unwrap() });
    let at = tokio::net::TcpListener::bind(of("LISTEN")).await.unwrap();
    saarthi_hub::serve(at, hub).await.unwrap();
}
