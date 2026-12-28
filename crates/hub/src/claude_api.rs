//! The Claude API relay (ADR-0051): a node sends a session's API request under one of the
//! hub's token names over `ClaudeApi`; the hub adds the token, sends it to Anthropic and
//! streams the answer back, so no token's value ever leaves the hub. Each answer's
//! rate-limit headers become the token's usage windows (ADR-0042). Of an account with a quota a copy of each
//! answer is read for what it used, and one more is refused when that is used up (ADR-0111).

use std::collections::HashMap;
use std::pin::Pin;

use reqwest::header::{ACCEPT_ENCODING, HeaderValue};
use saarthi_proto::control::v1::Model;
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::{Fact, Item, Role, fact::Body};
use saarthi_proto::node::v2::{ClaudeApiHead, ClaudeApiRequest, ClaudeApiResponse, ClaudeApiStatus, HttpHeader};
use tokio_stream::{Stream, StreamExt};
use tonic::{Status, Streaming};

use crate::accounts::{Credential, Windows};
use crate::node_service::{Hub, now_ms};
use crate::quotas::{Ask, Passing};
use crate::who::Who;

/// Where the requests go.
pub const UPSTREAM: &str = "https://api.anthropic.com";

/// A request body larger than this is refused rather than held in memory.
const MAX_BODY: usize = 64 << 20;

/// Unchanged windows are recorded again only after this long.
const USAGE_EVERY_MS: i64 = 60_000;

pub type ResponseStream = Pin<Box<dyn Stream<Item = Result<ClaudeApiResponse, Status>> + Send>>;

pub struct ClaudeApi {
    upstream: String,
    client: reqwest::Client,
    /// The windows last recorded per token, and when.
    recorded: std::sync::Mutex<HashMap<String, Windows>>,
    /// Each token's models as last listed (ADR-0093), and when.
    models: std::sync::Mutex<HashMap<String, (i64, Vec<Model>)>>,
}

/// How long an account's model list is kept before it is asked for again.
const MODELS_EVERY_MS: i64 = 3_600_000;

impl ClaudeApi {
    /// Relays to `upstream`, Anthropic's API but in tests.
    pub fn new(upstream: &str) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("a TLS client");
        Self {
            upstream: upstream.trim_end_matches('/').to_string(),
            client,
            recorded: Default::default(),
            models: Default::default(),
        }
    }

    /// The models the account behind `name` can use (ADR-0093, EXP-20261222-e14df0): its
    /// `GET /v1/models` with `token`, active models only, newest first; kept an hour, and the
    /// last list answered when the API cannot be reached.
    pub async fn models(&self, name: &str, token: &str) -> anyhow::Result<Vec<Model>> {
        // Not locked while the API is asked, which can take 20 s: another account's list, or
        // one already kept, does not wait for it.
        let kept = self.models.lock().expect("not poisoned").get(name).cloned();
        let now = now_ms();
        match kept {
            Some((at, list)) if now - at < MODELS_EVERY_MS => Ok(list),
            kept => match (self.fetch_models(token).await, kept) {
                (Ok(list), _) => {
                    self.models.lock().expect("not poisoned").insert(name.to_string(), (now, list.clone()));
                    Ok(list)
                }
                (Err(e), Some((_, list))) => {
                    tracing::warn!(token = %name, error = %format!("{e:#}"), "the Models API failed; answering the last list");
                    Ok(list)
                }
                (Err(e), None) => Err(e),
            },
        }
    }

    async fn fetch_models(&self, token: &str) -> anyhow::Result<Vec<Model>> {
        use anyhow::Context;
        let resp = self
            .client
            .get(format!("{}/v1/models?limit=1000", self.upstream))
            .bearer_auth(token)
            .header("anthropic-version", "2023-06-01")
            .header("anthropic-beta", "oauth-2025-04-20")
            .timeout(std::time::Duration::from_secs(20))
            .send()
            .await
            .context("asking the Models API")?;
        let status = resp.status();
        anyhow::ensure!(status.is_success(), "the Models API answered {status}");
        let bytes = resp.bytes().await.context("reading the Models API's answer")?;
        let body: serde_json::Value = serde_json::from_slice(&bytes).context("the Models API's answer is not JSON")?;
        Ok(models_of(&body))
    }
}

/// The active models in a Models API page, newest first, each with the efforts it takes.
pub fn models_of(body: &serde_json::Value) -> Vec<Model> {
    const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
    let mut models: Vec<Model> = body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["lifecycle"].as_str().is_none_or(|l| l == "active"))
        .filter_map(|m| {
            let id = m["id"].as_str()?.to_string();
            let effort = &m["capabilities"]["effort"];
            Some(Model {
                display_name: m["display_name"].as_str().unwrap_or(&id).to_string(),
                line: m["line"].as_str().unwrap_or_default().to_string(),
                efforts: EFFORTS.iter().filter(|e| effort[**e]["supported"] == true).map(|e| e.to_string()).collect(),
                created_ms: m["created_at"].as_str().map_or(0, day_ms),
                id,
            })
        })
        .collect();
    models.sort_by_key(|m| std::cmp::Reverse(m.created_ms));
    models
}

/// The day of an RFC 3339 time (`2026-12-21T00:00:00Z`) in Unix milliseconds, 0 when it
/// is not one; days are all the order of models needs.
fn day_ms(t: &str) -> i64 {
    let mut parts = t.get(..10).unwrap_or_default().split('-').map(|p| p.parse::<i64>());
    let (Some(Ok(y)), Some(Ok(m)), Some(Ok(d))) = (parts.next(), parts.next(), parts.next()) else {
        return 0;
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * 86_400_000
}

impl ClaudeApi {
    /// Whether `w` for `name` should be recorded now: changed, or not recorded lately.
    fn due(&self, name: &str, w: &Windows) -> bool {
        let mut recorded = self.recorded.lock().expect("not poisoned");
        let fresh = recorded.get(name).is_some_and(|last| {
            w.time_ms - last.time_ms < USAGE_EVERY_MS
                && (last.five_hour_pct, last.five_hour_resets_s, last.seven_day_pct, last.seven_day_resets_s)
                    == (w.five_hour_pct, w.five_hour_resets_s, w.seven_day_pct, w.seven_day_resets_s)
        });
        if !fresh {
            recorded.insert(name.to_string(), w.clone());
        }
        !fresh
    }
}

/// Headers that belong to one hop, or that the hub sets itself.
fn passes(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "host"
            | "authorization"
            | "x-api-key"
            | "connection"
            | "keep-alive"
            | "proxy-connection"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "content-length"
    )
}

/// The token's windows from an answer's unified rate-limit headers: utilization from 0 to
/// 1 and resets in Unix seconds, as [`crate::accounts::windows`] reads them from a
/// session's stream. None when the answer carries neither window.
pub fn windows(headers: &reqwest::header::HeaderMap, time_ms: i64) -> Option<Windows> {
    let get = |k: &str| headers.get(format!("anthropic-ratelimit-unified-{k}"))?.to_str().ok().map(str::to_string);
    let pct = |k: &str| get(k)?.parse::<f64>().ok().map(|u| (u * 1000.0).round() / 10.0);
    let resets = |k: &str| get(k)?.parse::<i64>().ok();
    let w = Windows {
        time_ms,
        five_hour_pct: pct("5h-utilization"),
        five_hour_resets_s: resets("5h-reset"),
        seven_day_pct: pct("7d-utilization"),
        seven_day_resets_s: resets("7d-reset"),
    };
    (w.five_hour_pct.is_some() || w.seven_day_pct.is_some()).then_some(w)
}

/// Serves one `ClaudeApi` stream for the node `node`.
pub async fn relay(hub: &Hub, node: &str, mut inbound: Streaming<ClaudeApiRequest>) -> Result<ResponseStream, Status> {
    let first = inbound.message().await?.ok_or_else(|| Status::invalid_argument("an empty request"))?;
    let head = first.head.ok_or_else(|| Status::invalid_argument("the first message carries the request head"))?;
    let node_id = hub.registered(node).await?;
    // What it costs is that session's: one of another node's cannot be named. One the hub has not heard of yet may
    // be about to be told of.
    let failed = |e: anyhow::Error| Status::internal(format!("{e:#}"));
    let known = hub.db.launched_by(&head.session).await.map_err(failed)?;
    if !head.session.is_empty() && !hub.db.may_name(&node_id, &head.session).await.map_err(failed)? {
        tracing::warn!(%node, session = %head.session, "refused a Claude API request in another node's session");
        return Err(Status::permission_denied("that session is not this node's"));
    }
    let whose = Whose {
        person: match &known {
            Some((_, by)) => {
                let s = Session { id: head.session.clone(), launched_by: by.clone(), ..Default::default() };
                hub.authz.line(&node_id, &s).person
            }
            None => hub.authz.owner_of(&format!("nodeid:{node_id}")),
        },
        // One that names none, or none that is known, is a program's on that machine.
        counted: if head.session.is_empty() { crate::quotas::of_a_machine(node) } else { head.session.clone() },
        node: node_id,
    };
    if let Err(refusal) = whose.may_spend(hub, &head.account, &head.session).await {
        return Ok(refusal);
    }
    if known.is_none() && !head.session.is_empty() && hub.quotas.counts(&head.account) {
        hub.db.note_unknown(&head.session, node).await.map_err(failed)?;
    }
    if !saarthi_proto::relayed::is_v1(&head.path) {
        tracing::warn!(%node, path = %head.path, "refused a Claude API request outside /v1/");
        return Err(Status::permission_denied("the hub relays only the Claude API's /v1/"));
    }
    let method = reqwest::Method::from_bytes(head.method.as_bytes())
        .map_err(|_| Status::invalid_argument("not an HTTP method"))?;
    let mut body = first.body;
    while let Some(m) = inbound.message().await? {
        body.extend_from_slice(&m.body);
        if body.len() > MAX_BODY {
            return Err(Status::resource_exhausted("the request body is too large"));
        }
    }
    let (say, said) = tokio::sync::oneshot::channel();
    let first_word_counts = head.hears_waits && hub.quotas.counts(&head.account);
    let answer = answer(hub.clone(), node.to_string(), whose, head, method, body, say);
    if first_word_counts { first_word(answer, said).await } else { answer.await }
}

/// Whom a request is for.
struct Whose {
    /// The machine's id, and the person whom its session is for.
    node: String,
    person: String,
    /// The session that a quota counts it for.
    counted: String,
}

impl Whose {
    /// Whether it may be answered under an account now: the machine may use it and the person may. If not, the answer that
    /// ends its turn (ADR-0113).
    async fn may_spend(&self, hub: &Hub, account: &str, session: &str) -> Result<(), ResponseStream> {
        let (on, none) = (crate::authz::Res::Account(account), || serde_json::json!({}));
        let person = Who::Person(self.person.clone());
        let there = hub.accounts.has(account);
        if there
            && hub.authz.check(&person, "UseAccount", on, none()).is_ok()
            && hub.authz.check_node(&self.node, "UseAccount", on, none()).is_ok()
        {
            return Ok(());
        }
        let person = &self.person;
        let words = match there {
            true => format!(
                "saarthi: {person} may not use the account {account} any more. Its owner or an admin can share it again; \
                 until then, go on under another account."
            ),
            false => format!("saarthi: the hub has the account {account} no more. Go on under another account."),
        };
        tracing::info!(%account, session = %self.counted, "refused a Claude API request: {words}");
        note_refused(hub, session, &words, "", account, None).await;
        Err(refusal(&words, None))
    }
}

/// An answer that begins with what it waits for, if it comes to wait.
async fn first_word(
    answer: impl Future<Output = Result<ResponseStream, Status>> + Send + 'static,
    said: tokio::sync::oneshot::Receiver<String>,
) -> Result<ResponseStream, Status> {
    let mut answer = Box::pin(answer);
    let words = tokio::select! {
        answer = &mut answer => return answer,
        Ok(words) = said => words,
    };
    Ok(crate::control::async_stream(|tx| async move {
        if tx.send(Ok(ClaudeApiResponse { waits: words, ..Default::default() })).await.is_err() {
            return;
        }
        let mut pieces = tokio::select! {
            answer = answer => match answer {
                Ok(pieces) => pieces,
                Err(e) => return drop(tx.send(Err(e)).await),
            },
            // Whoever asked has hung up, and is in the line no more.
            () = tx.closed() => return,
        };
        while let Some(piece) = pieces.next().await {
            if tx.send(piece).await.is_err() {
                return;
            }
        }
    }))
}

/// Has the API answer a request once it has room. `say` hears what it waits for.
async fn answer(
    hub: Hub,
    node: String,
    whose: Whose,
    head: ClaudeApiHead,
    method: reqwest::Method,
    body: Vec<u8>,
    say: tokio::sync::oneshot::Sender<String>,
) -> Result<ResponseStream, Status> {
    let (hub, node) = (&hub, node.as_str());
    // What it is judged as. Where it goes is read again with the secret, below.
    let at = hub.server_of(&head.account);
    let asked = match at.map(|s| s.takes(method.as_str(), &head.path, &body)).transpose() {
        Ok(asked) => asked,
        Err(words) => {
            tracing::warn!(%node, account = %head.account, "refused a request: {words}");
            return Ok(refusal(&words, None));
        }
    };
    let mut passing = match asked.is_some() || costs(&method, &head.path) {
        true => match enter(hub, &whose, &head, &body, asked.as_ref().map(|a| a.most), say).await? {
            Ok(passing) => passing,
            Err(refusal) => return Ok(refusal),
        },
        false => None,
    };
    // It may have waited for its turn for minutes.
    if let Err(refusal) = whose.may_spend(hub, &head.account, &head.session).await {
        return Ok(refusal);
    }
    let mut headers = reqwest::header::HeaderMap::new();
    for h in &head.headers {
        if !passes(&h.name) {
            continue;
        }
        if let (Ok(n), Ok(v)) = (
            reqwest::header::HeaderName::from_bytes(h.name.as_bytes()),
            reqwest::header::HeaderValue::from_bytes(&h.value),
        ) {
            headers.append(n, v);
        }
    }
    let token = match (hub.accounts.credential(&head.account, &hub.servers), at, asked) {
        (Some(Credential::Anthropic { token }), None, _) => token,
        (Some(Credential::At { server, key }), Some(was), Some(asked)) if server.name == was.name => {
            return at_a_server(hub, server, &head, &key, asked, passing).await;
        }
        (None, ..) => return Err(Status::not_found(format!("the hub has no account named {}", head.account))),
        _ => {
            let account = &head.account;
            let words =
                format!("saarthi: {account} became an account of another provider's while this waited: send it again");
            tracing::warn!(%node, %account, "refused a request: {words}");
            return Ok(refusal(&words, None));
        }
    };
    let bearer = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| Status::internal("the account's token is not valid in a header"))?;
    headers.insert(reqwest::header::AUTHORIZATION, bearer);
    // Of what claude takes, the one that can be read here too. It is what the API answers with anyway.
    if passing.is_some() {
        let zipped = headers.get_all(ACCEPT_ENCODING).iter().any(|v| v.to_str().is_ok_and(|v| v.contains("gzip")));
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static(if zipped { "gzip" } else { "identity" }));
    }
    let resp = hub
        .claude_api
        .client
        .request(method, format!("{}{}", hub.claude_api.upstream, head.path))
        .headers(headers)
        .body(body)
        .send()
        .await
        .map_err(|e| {
            tracing::warn!(%node, error = %e, "the Claude API could not be reached");
            Status::unavailable(format!("the hub could not reach the Claude API: {e}"))
        })?;
    let status = resp.status();
    tracing::debug!(%node, account = %head.account, path = %head.path, %status, "relayed a Claude API request");
    let said = windows(resp.headers(), now_ms());
    if let Some(passing) = &mut passing {
        let of = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        passing.head(status.is_success(), of, said.clone()).await;
    }
    if let Some(w) = said
        && hub.claude_api.due(&head.account, &w)
    {
        record_usage(hub, node, &head.account, &head.session, w);
    }
    // Which account served this answer, by its request id, which the transcript names too
    // (phase PHS-20261214-rk9bm8 item 22, EXP-20261216-jz81e0): off the answer's path.
    if let Some(rid) = resp.headers().get("request-id").and_then(|v| v.to_str().ok()).filter(|r| !r.is_empty()) {
        let (hub, rid, node_id) = (hub.clone(), rid.to_string(), whose.node.clone());
        let (session, name) = (head.session.clone(), head.account.clone());
        tokio::spawn(async move {
            if let Err(e) = hub.db.record_answer_account(&rid, &node_id, &session, &name, now_ms()).await {
                tracing::warn!(error = %format!("{e:#}"), "recording which account served an answer failed");
            }
        });
    }
    let out = ClaudeApiStatus {
        status: status.as_u16() as u32,
        headers: resp
            .headers()
            .iter()
            .filter(|(n, _)| passes(n.as_str()))
            .map(|(n, v)| HttpHeader { name: n.as_str().to_string(), value: v.as_bytes().to_vec() })
            .collect(),
    };
    let account = head.account.clone();
    let head = tokio_stream::once(Ok(ClaudeApiResponse { head: Some(out), ..Default::default() }));
    let node = node.to_string();
    // A piece as hyper reads it, well under the node's message limit.
    let body = resp.bytes_stream().map(move |chunk| match chunk {
        Ok(bytes) => Ok(ClaudeApiResponse { body: bytes.to_vec(), ..Default::default() }),
        Err(e) => {
            tracing::warn!(node = %node, error = %e, "the Claude API's answer broke off");
            Err(Status::unavailable(format!("the Claude API's answer broke off: {e}")))
        }
    });
    if let Some(passing) = passing {
        return Ok(Box::pin(head.chain(counted(hub.clone(), account, passing, Box::pin(body)))));
    }
    Ok(Box::pin(head.chain(body)))
}

/// The answer of a server of somebody's own (ADR-0108). It may show the key it was asked with, which goes to nobody.
async fn at_a_server(
    hub: &Hub,
    server: &crate::servers::Server,
    head: &ClaudeApiHead,
    key: &str,
    asked: crate::servers::Asked,
    mut passing: Option<Passing>,
) -> Result<ResponseStream, Status> {
    let headers = server.headers(&head.headers, key).map_err(|e| Status::internal(format!("{e:#}")))?;
    // From here on it costs something, though whoever asked may hang up before a word comes back.
    if let Some(passing) = &mut passing {
        passing.goes(asked.at_least);
    }
    let sent = hub.asks_servers.post(server.url()).headers(headers).body(asked.body).send().await;
    let resp = sent.map_err(|e| {
        if let Some(passing) = passing.as_mut().filter(|_| e.is_connect()) {
            passing.never_went();
        }
        // By its address one would know the owner's network.
        tracing::warn!(server = %server.name, error = %e, "a server of one's own could not be reached");
        Status::internal(format!("the hub could not reach {}", server.name))
    })?;
    let status = resp.status();
    tracing::debug!(account = %head.account, server = %server.name, %status, "relayed a request to a server of one's own");
    let mut cover = crate::servers::Cover::new(key);
    let mut back = Vec::new();
    for (name, value) in resp.headers().iter().filter(|(n, _)| crate::servers::comes_back(n.as_str())) {
        if !crate::servers::Cover::new(key).finds(value.as_bytes()) {
            back.push(HttpHeader { name: name.as_str().into(), value: value.as_bytes().to_vec() });
        }
    }
    if let Some(passing) = &mut passing {
        let of = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        passing.head(status.is_success(), of, None).await;
    }
    if let Some(words) = server.instead(status, &head.account) {
        tracing::error!(account = %head.account, %status, "{words}");
        return Ok(refusal(&words, None));
    }
    let head_ = ClaudeApiStatus { status: status.as_u16().into(), headers: back };
    let first = tokio_stream::once(Ok(ClaudeApiResponse { head: Some(head_), ..Default::default() }));
    let name = server.name.clone();
    let mut pieces = resp.bytes_stream();
    let body = crate::control::async_stream(|tx| async move {
        loop {
            let piece = tokio::select! {
                piece = pieces.next() => piece,
                // Whoever asked has hung up: the server is to stop writing.
                () = tx.closed() => return,
            };
            let last = piece.is_none();
            let piece = match piece {
                Some(Ok(bytes)) => Ok(cover.take(&bytes)),
                None => Ok(cover.rest()),
                Some(Err(e)) => {
                    tracing::warn!(server = %name, error = %e, "an answer broke off");
                    Err(Status::unavailable(format!("the answer of {name} broke off")))
                }
            };
            let over = last || piece.is_err();
            let some = piece.as_ref().map_or(true, |p| !p.is_empty());
            if some && tx.send(piece.map(|body| ClaudeApiResponse { body, ..Default::default() })).await.is_err()
                || over
            {
                return;
            }
        }
    });
    Ok(match passing {
        Some(passing) => Box::pin(first.chain(counted(hub.clone(), head.account.clone(), passing, body))),
        None => Box::pin(first.chain(body)),
    })
}

/// Whether a request uses something of its account: counting the tokens of one does not. A path that the API may read
/// otherwise than it is written, as `/v1/%6dessages`, counts as one that does: claude writes none so.
fn costs(method: &reqwest::Method, path: &str) -> bool {
    let path = path.split('?').next().unwrap_or_default();
    let asks = ["/v1/messages", "/v1/complete"].iter().any(|p| path.starts_with(p));
    let odd = path.contains('%') || path.contains("//");
    method == reqwest::Method::POST && (asks || odd) && path != "/v1/messages/count_tokens"
}

/// Waits until a request has room under every quota that it is under; with one that is used up, the answer that ends
/// its turn ([[EXP-20261225-qemdsq]]).
async fn enter(
    hub: &Hub,
    whose: &Whose,
    head: &ClaudeApiHead,
    body: &[u8],
    most: Option<u64>,
    say: tokio::sync::oneshot::Sender<String>,
) -> Result<Result<Option<Passing>, ResponseStream>, Status> {
    #[derive(serde::Deserialize)]
    struct Asks {
        max_tokens: Option<u64>,
    }
    let (account, session) = (head.account.as_str(), head.session.as_str());
    if !hub.quotas.counts(account) {
        return Ok(Ok(None));
    }
    let most = match most.map_or_else(|| serde_json::from_slice::<Asks>(body).map(|a| a.max_tokens.unwrap_or(0)), Ok) {
        Ok(most) => most,
        Err(e) => {
            let words = format!("saarthi: {account} has a quota, and how much this may take of it cannot be read: {e}");
            tracing::warn!(%session, "refused a Claude API request: {words}");
            return Ok(Err(refusal(&words, None)));
        }
    };
    let waits = |stand: crate::quotas::Stand| {
        let _ = say.send(stand.waits_at_a_terminal());
        say_that_it_waits(hub, &whose.node, session, stand);
    };
    let entered = hub.quotas.enter(Ask { account, session: &whose.counted, body, most }, waits).await;
    let stand = match entered.map_err(|e| Status::internal(format!("the quotas could not be read: {e:#}")))? {
        Ok(passing) => return Ok(Ok(passing)),
        Err(stand) => stand,
    };
    let words = if stand.is_spent() { stand.words() } else { stand.never_came() };
    tracing::info!(%account, %session, quota = %stand.quota.id, "refused a Claude API request: {words}");
    note_refused(hub, session, &words, &stand.quota.id, account, stand.until_ms).await;
    Ok(Err(refusal(&words, stand.until_ms)))
}

/// Keeps why a session is refused before it is told, as its turn's end may come at once.
async fn note_refused(hub: &Hub, session: &str, words: &str, quota: &str, account: &str, until_ms: Option<i64>) {
    if !session.is_empty()
        && let Err(e) = hub.db.note_refused(session, words, quota, account, until_ms.unwrap_or_default()).await
    {
        tracing::warn!(error = %format!("{e:#}"), "a refusal was not kept: the turn will not say what refused it");
    }
}

/// The answer that ends a turn with these words after one request, and that claude does not ask for again
/// ([[EXP-20261225-qemdsq]]).
fn refusal(words: &str, until_ms: Option<i64>) -> ResponseStream {
    let mut headers = vec![("content-type", "application/json".to_string()), ("x-should-retry", "false".into())];
    if let Some(until) = until_ms {
        headers.push(("retry-after", ((until - now_ms()) / 1000).max(1).to_string()));
    }
    let named = |(name, value): (&str, String)| HttpHeader { name: name.into(), value: value.into_bytes() };
    let head = ClaudeApiStatus { status: 402, headers: headers.into_iter().map(named).collect() };
    let error = serde_json::json!({"type": "billing_error", "message": words});
    let body = serde_json::json!({"type": "error", "error": error}).to_string().into_bytes();
    Box::pin(tokio_stream::iter([
        Ok(ClaudeApiResponse { head: Some(head), ..Default::default() }),
        Ok(ClaudeApiResponse { body, ..Default::default() }),
    ]))
}

/// Says in a session's conversation, once a turn, that it waits for its turn at a quota.
fn say_that_it_waits(hub: &Hub, node: &str, session: &str, stand: crate::quotas::Stand) {
    let (hub, node, session) = (hub.clone(), node.to_string(), session.to_string());
    tokio::spawn(async move {
        let said = async {
            let turn = hub.db.latest_turn(&session).await?;
            if session.is_empty() || !hub.quotas.first_wait_of(&session, turn) {
                return Ok(());
            }
            let item = Item {
                id: format!("waits-{turn}"),
                role: Role::Notice.into(),
                text: stand.waits(),
                ..Default::default()
            };
            for s in hub.db.said(&node, &session, now_ms(), vec![Fact { body: Some(Body::Item(item)) }]).await? {
                crate::node_service::tell(&hub, s).await?;
            }
            anyhow::Ok(())
        };
        if let Err(e) = said.await {
            tracing::warn!(error = %format!("{e:#}"), "a session could not say that it waits");
        }
    });
}

/// Tells of the quotas of an account that are nearly or wholly used up, each once in its period.
fn tell_of_marks(hub: &Hub, account: &str) {
    let (hub, account) = (hub.clone(), account.to_string());
    tokio::spawn(async move {
        let said = async { anyhow::Ok((hub.quotas.stand(now_ms()).await?, hub.quotas.held(&account).await?)) };
        match said.await {
            Ok((all, mut held)) => {
                for s in all.iter().filter(|s| s.quota.account == account) {
                    hub.notifier.quota(s, held.remove(&s.quota.id).unwrap_or_default()).await;
                }
            }
            Err(e) => tracing::warn!(error = %format!("{e:#}"), "how the quotas stand could not be told"),
        }
    });
}

/// The same pieces, each counted before it goes on.
fn counted(hub: Hub, account: String, passing: Passing, body: ResponseStream) -> ResponseStream {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tokio::spawn(async move {
        let (mut passing, mut body) = (passing, body);
        while let Some(piece) = tokio::select! {
            piece = body.next() => piece,
            // Whoever asked has hung up.
            () = tx.closed() => None,
        } {
            if let Ok(piece) = &piece {
                passing.piece(&piece.body).await;
            }
            if tx.send(piece).await.is_err() {
                break;
            }
        }
        passing.end().await;
        tell_of_marks(&hub, &account);
    });
    Box::pin(tokio_stream::wrappers::ReceiverStream::new(rx))
}

/// Records the windows on the token and alerts on them, off the request's path.
fn record_usage(hub: &Hub, node: &str, name: &str, session: &str, w: Windows) {
    let (hub, node, name, session) = (hub.clone(), node.to_string(), name.to_string(), session.to_string());
    tokio::spawn(async move {
        if let Err(e) = hub.db.record_account_windows(&name, &session, &w).await {
            tracing::warn!(error = %format!("{e:#}"), "recording a token's usage failed");
            return;
        }
        match hub.db.node_id(&node).await {
            Ok(Some(id)) => hub.notifier.token_usage(&name, &id, &w).await,
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %format!("{e:#}"), "finding the node failed"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_windows_from_the_unified_headers() {
        let mut h = reqwest::header::HeaderMap::new();
        for (k, v) in [
            ("anthropic-ratelimit-unified-5h-utilization", "0.57"),
            ("anthropic-ratelimit-unified-5h-reset", "1794670200"),
            ("anthropic-ratelimit-unified-7d-utilization", "0.13"),
            ("anthropic-ratelimit-unified-7d-reset", "1795172400"),
            ("anthropic-ratelimit-unified-status", "allowed"),
        ] {
            h.insert(k, v.parse().unwrap());
        }
        let w = windows(&h, 9).unwrap();
        assert_eq!(
            (w.time_ms, w.five_hour_pct, w.five_hour_resets_s, w.seven_day_pct, w.seven_day_resets_s),
            (9, Some(57.0), Some(1794670200), Some(13.0), Some(1795172400))
        );
        assert!(windows(&reqwest::header::HeaderMap::new(), 9).is_none());
    }

    /// One account's list is not held up by another's that is slow to come.
    #[tokio::test]
    async fn a_slow_accounts_models_do_not_hold_up_anothers() {
        let app = axum::Router::new().fallback(|headers: axum::http::HeaderMap| async move {
            if headers["authorization"] == "Bearer tok-slow" {
                std::future::pending::<()>().await;
            }
            r#"{"data": [{"id": "claude-opus-5-6"}]}"#
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = std::sync::Arc::new(ClaudeApi::new(&format!("http://{}", listener.local_addr().unwrap())));
        tokio::spawn(async move { axum::serve(listener, app).await });
        let slow = tokio::spawn({
            let api = api.clone();
            async move { api.models("slow", "tok-slow").await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let quick = tokio::time::timeout(std::time::Duration::from_secs(2), api.models("quick", "tok-quick")).await;
        assert_eq!(quick.expect("held up by the slow one").unwrap()[0].id, "claude-opus-5-6");
        assert!(!slow.is_finished());
        slow.abort();
    }

    #[test]
    fn unchanged_windows_are_recorded_once_a_minute() {
        let api = ClaudeApi::new(UPSTREAM);
        let w = |t: i64, pct: f64| Windows {
            time_ms: t,
            five_hour_pct: Some(pct),
            five_hour_resets_s: None,
            seven_day_pct: None,
            seven_day_resets_s: None,
        };
        assert!(api.due("work", &w(0, 1.0)));
        assert!(!api.due("work", &w(1_000, 1.0)));
        assert!(api.due("work", &w(2_000, 2.0)));
        assert!(api.due("personal", &w(2_000, 2.0)));
        assert!(!api.due("work", &w(30_000, 2.0)));
        assert!(api.due("work", &w(62_000, 2.0)));
    }

    /// Where the API sends one on to is for whoever asked: followed here it would be asked for with the token, and it was
    /// not looked at whether it is of `/v1/`.
    #[tokio::test]
    async fn a_redirect_is_not_followed() {
        let on = |r: axum::extract::Request| async move {
            use axum::response::IntoResponse;
            match r.uri().path() {
                "/v1/on" => axum::response::Redirect::temporary("/api/oauth/profile").into_response(),
                _ => "of the account".into_response(),
            }
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = ClaudeApi::new(&format!("http://{}", listener.local_addr().unwrap()));
        tokio::spawn(async move { axum::serve(listener, axum::Router::new().fallback(on)).await });
        let answer = api.client.get(format!("{}/v1/on", api.upstream)).send().await.unwrap();
        assert_eq!(answer.status(), 307, "{}", answer.text().await.unwrap());
    }

    /// The API may read a path otherwise than it is written here: one that is written in an odd way costs something, or
    /// a session with a quota would go round it.
    #[test]
    fn no_way_of_writing_a_path_is_free_but_that_of_counting() {
        let post = |path: &str| costs(&reqwest::Method::POST, path);
        for path in [
            "/v1/messages",
            "/v1/messages?beta=true",
            "/v1/messages/batches",
            "/v1/%6dessages",
            "/v1//messages",
            "/v1/messages/count%5ftokens",
            "/v1/messages/count_tokens/",
            "/v1/complete",
        ] {
            assert!(post(path), "{path}");
        }
        for path in ["/v1/messages/count_tokens", "/v1/messages/count_tokens?beta=true&a=%20", "/v1/files"] {
            assert!(!post(path), "{path}");
        }
        assert!(!costs(&reqwest::Method::GET, "/v1/models/claude-opus-5-6%5B1m%5D"));
    }

    #[test]
    fn the_token_and_hop_headers_never_pass() {
        for h in ["Authorization", "x-api-key", "Host", "Content-Length", "Connection"] {
            assert!(!passes(h), "{h}");
        }
        assert!(passes("anthropic-beta"));
    }

    #[test]
    fn reads_the_active_models_newest_first_with_their_efforts() {
        // As the Models API answered on 2026-12-22 (RUN-20261222-e1g04a), trimmed.
        let level = |on: bool| json!({"supported": on});
        let body = json!({"data": [
            {"id": "claude-opus-4-5-20251101", "display_name": "Claude Opus 4.5", "line": "opus",
             "lifecycle": "deprecated", "created_at": "2025-11-24T00:00:00Z", "capabilities": {}},
            {"id": "claude-haiku-4-5-20251001", "display_name": "Claude Haiku 4.5", "line": "haiku",
             "lifecycle": "active", "created_at": "2025-10-15T00:00:00Z",
             "capabilities": {"effort": {"supported": false}}},
            {"id": "claude-opus-5-6", "display_name": "Claude Opus 5.6", "line": "opus",
             "lifecycle": "active", "created_at": "2026-12-21T00:00:00Z",
             "capabilities": {"effort": {"supported": true, "low": level(true), "medium": level(true),
                                         "high": level(true), "xhigh": level(true), "max": level(true)}}},
            {"id": "claude-sonnet-4-6", "display_name": "Claude Sonnet 4.6", "line": "sonnet",
             "lifecycle": "active", "created_at": "2026-02-17T00:00:00Z",
             "capabilities": {"effort": {"supported": true, "low": level(true), "medium": level(true),
                                         "high": level(true), "xhigh": level(false), "max": level(true)}}},
        ]});
        let m = models_of(&body);
        let ids: Vec<&str> = m.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            ["claude-opus-5-6", "claude-sonnet-4-6", "claude-haiku-4-5-20251001"],
            "active only, newest first"
        );
        assert_eq!((m[0].display_name.as_str(), m[0].line.as_str()), ("Claude Opus 5.6", "opus"));
        assert_eq!(m[0].efforts, ["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(m[1].efforts, ["low", "medium", "high", "max"], "only the levels it takes");
        assert!(m[2].efforts.is_empty());
        assert_eq!(day_ms("2026-12-21T00:00:00Z"), 1_797_811_200_000);
        assert_eq!(day_ms("1970-01-01T00:00:00Z"), 0);
    }
}
