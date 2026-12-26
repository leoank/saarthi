//! Not kept: a hub with its page, on fixed ports, and an API that answers as Anthropic's does.
use saarthi_hub::{
    accounts::Accounts,
    config::Config,
    node_service::{Hub, now_ms},
    people::SecretsKey,
    tokens::Tokens,
};
use std::sync::atomic::{AtomicU64, Ordering};
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn play() {
    tracing_subscriber::fmt().with_ansi(false).init();
    let dir = std::path::PathBuf::from(std::env::var("PLAY").unwrap());
    static USED: AtomicU64 = AtomicU64::new(300);
    let app = axum::Router::new().fallback(|r: axum::extract::Request| async move {
        if r.uri().path().starts_with("/v1/models") {
            return axum::http::Response::builder().header("content-type","application/json").body(axum::body::Body::from(r#"{"data":[{"id":"claude-opus-5-6","display_name":"Claude Opus 5.6","line":"opus","lifecycle":"active","created_at":"2026-12-01T00:00:00Z"}]}"#)).unwrap();
        }
        // Each answer is three thousandths of a week.
        let used = USED.fetch_add(20, Ordering::Relaxed) as f64 / 1000.0;
        let reset = |s: i64| ((now_ms() / 86_400_000 + 1) * 86_400 + s).to_string();
        let body = "event: x\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"claude-opus-5-6\",\"usage\":{\"input_tokens\":1000,\"output_tokens\":0}}}\n\nevent: x\ndata: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":2000}}\n\n";
        axum::http::Response::builder().header("content-type", "text/event-stream")
            .header("anthropic-ratelimit-unified-7d-utilization", used.to_string())
            .header("anthropic-ratelimit-unified-7d-reset", reset(3 * 86_400))
            .header("anthropic-ratelimit-unified-5h-utilization", (used / 2.0).to_string())
            .header("anthropic-ratelimit-unified-5h-reset", reset(0))
            .body(axum::body::Body::from(body)).unwrap()
    });
    let api = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = format!("http://{}", api.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(api, app).await });
    let origin = saarthi_hub::admin::origin("http://localhost:28701").unwrap();
    let cfg = Config {
        accounts: Accounts::parse("work t-work\n").unwrap(),
        upstream,
        owner: Some("ank".into()),
        admin_origin: Some(origin.clone()),
        secrets_key: Some(SecretsKey::parse(&"7".repeat(64)).unwrap()),
        invites: saarthi_hub::invites::Invites::new("home".into(), Some("http://127.0.0.1:28700".into()), None),
        ..Config::new(dir.join("hub.db"), Tokens::default(), Tokens::default())
    };
    let hub = Hub::build(cfg).await.unwrap();
    let admin = saarthi_hub::admin::Admin::new(hub.clone(), &origin).unwrap();
    let page = tokio::net::TcpListener::bind("127.0.0.1:28701").await.unwrap();
    tokio::spawn(async move { saarthi_hub::admin::serve(page, admin, None).await.unwrap() });
    let (h, sock) = (hub.clone(), dir.join("hub.sock"));
    tokio::spawn(async move { saarthi_hub::socket::serve(&sock, h).await.unwrap() });
    tokio::spawn(saarthi_hub::node_service::look_after_agents(hub.clone(), saarthi_hub::node_service::LOOK_EVERY));
    let at = tokio::net::TcpListener::bind("127.0.0.1:28700").await.unwrap();
    saarthi_hub::serve(at, hub).await.unwrap();
}
