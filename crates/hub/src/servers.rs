//! Servers of models that belong to whoever runs the hub, each a provider of accounts beside Anthropic (ADR-0108). What they are
//! called, where they are and which models they have is in a file of the hub's machine, as an account's key is sent there: no
//! page and no call can say it. An account at one is a name, the server's, and a key.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use saarthi_harness::{COMPLETIONS, MESSAGES};
use saarthi_proto::control::v1::Model;
use saarthi_proto::node::v2 as node;
use saarthi_proto::node::v2::HttpHeader;
use url::Url;

/// The provider of an account that the file of accounts gives no other.
pub const ANTHROPIC: &str = "anthropic";
/// Those that are known and not offered: nobody has tried a key of theirs yet.
const UNTRIED: [&str; 2] = ["openai", "google"];

/// The one call that a session may make of a server.
const CALL: &str = "/v1/chat/completions";

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    #[serde(skip)]
    pub name: String,
    /// Where its `/chat/completions` is, as this machine reaches it.
    address: String,
    pub models: BTreeMap<String, Served>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Served {
    /// How many tokens it reads, and writes in one answer.
    context: u64,
    output: u64,
    #[serde(default)]
    images: bool,
    /// The harness's levels of thinking, each as the server says it.
    #[serde(default)]
    efforts: BTreeMap<String, String>,
}

/// Those of the file, and what they are asked with.
#[derive(Clone, Default)]
pub struct Servers(Arc<BTreeMap<String, Server>>);

/// The levels in the order of their names' meaning, as clients list them.
const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

impl Servers {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text).with_context(|| path.display().to_string())
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut all: BTreeMap<String, Server> = toml::from_str(text)?;
        for (name, server) in &mut all {
            ensure!(crate::people::valid_name(name), "{name}: a server's name is letters, digits, - and _ only");
            let taken = [ANTHROPIC, crate::accounts::LOCAL].iter().chain(&UNTRIED).any(|n| n == name);
            ensure!(!taken, "a server may not be called {name}, which is another provider");
            server.address = address(&server.address).with_context(|| format!("the address of {name}"))?;
            ensure!(!server.models.is_empty(), "{name} has no models");
            for (id, m) in &server.models {
                let word = !id.is_empty() && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_graphic());
                ensure!(word, "{name}: {id:?} is no model's name");
                ensure!(m.context > 0 && m.output > 0, "{name}: {id} has no context or no output");
                if let Some(odd) = m.efforts.keys().find(|e| !LEVELS.contains(&e.as_str())) {
                    bail!("{name}: {id} has a level {odd}, and there are {}", LEVELS.join(", "));
                }
            }
            server.name.clone_from(name);
        }
        Ok(Self(Arc::new(all)))
    }

    pub fn get(&self, provider: &str) -> Option<&Server> {
        self.0.get(provider)
    }

    pub fn names(&self) -> Vec<&str> {
        self.0.keys().map(String::as_str).collect()
    }

    /// Whether an account can be of `provider`, or why not.
    pub fn offers(&self, provider: &str) -> Result<(), String> {
        if provider == ANTHROPIC || self.0.contains_key(provider) {
            return Ok(());
        }
        Err(match UNTRIED.contains(&provider) {
            true => {
                format!("accounts of {provider} are not offered yet: nobody has tried a key of theirs with saarthi")
            }
            false => format!(
                "the hub knows no provider {provider}: a server of your own is named in its --model-servers file"
            ),
        })
    }

    /// What `provider` speaks and an account of it is, as a harness is asked whether it takes it.
    pub fn speaks(&self, provider: &str) -> (&'static str, &'static str) {
        if provider == ANTHROPIC { (MESSAGES, "oauth-token") } else { (COMPLETIONS, "api-key") }
    }
}

/// An address that a key can be sent to: over TLS, or where nobody else is on the way.
fn address(typed: &str) -> Result<String> {
    let url = Url::parse(typed)?;
    let bare =
        url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none();
    ensure!(bare, "no user, no query and no fragment in it");
    let own = match url.host() {
        None => bail!("it names no host"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback() || ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
        Some(url::Host::Domain(name)) => name == "localhost" || name.trim_end_matches('.').ends_with(".ts.net"),
    };
    match url.scheme() {
        "https" => {}
        "http" if own => {}
        "http" => bail!("over plain http the key could be read on the way: https, or this machine, or the tailnet"),
        other => bail!("{other} is no way to ask it"),
    }
    Ok(url.as_str().trim_end_matches('/').to_string())
}

impl Server {
    /// Its models as a node is told of them.
    pub fn told(&self) -> Vec<node::ServedModel> {
        let model = |(id, m): (&String, &Served)| node::ServedModel {
            id: id.clone(),
            context: m.context,
            output: m.output,
            images: m.images,
            efforts: m.efforts.clone().into_iter().collect(),
        };
        self.models.iter().map(model).collect()
    }

    /// Its models as a client picks one.
    pub fn models(&self) -> Vec<Model> {
        let efforts =
            |m: &Served| LEVELS.iter().filter(|l| m.efforts.contains_key(**l)).map(|l| l.to_string()).collect();
        let model = |(id, m): (&String, &Served)| Model {
            id: id.clone(),
            display_name: id.clone(),
            efforts: efforts(m),
            ..Default::default()
        };
        self.models.iter().map(model).collect()
    }

    /// The model that is meant by its name, or with the server's before it.
    pub fn has(&self, model: &str) -> bool {
        let bare = model.strip_prefix(&self.name).and_then(|m| m.strip_prefix('/')).unwrap_or(model);
        self.models.contains_key(model) || self.models.contains_key(bare)
    }

    /// How many tokens one of its models reads; 0 for one that it has not.
    pub fn context(&self, model: &str) -> u64 {
        self.models.get(model).map_or(0, |m| m.context)
    }

    /// The one that a start takes that names none, as its node does.
    pub fn first(&self) -> &str {
        self.models.keys().next().map(String::as_str).unwrap_or_default()
    }

    pub fn has_not(&self, model: &str) -> String {
        let all = self.models.keys().map(String::as_str).collect::<Vec<_>>().join(", ");
        format!("{} has no model {model}, but {all}", self.name)
    }

    /// Why a session's request is not passed on, if it is not: it is another call, or for a model that is not in the file.
    pub fn refuses(&self, method: &str, path: &str, body: &[u8]) -> Option<String> {
        #[derive(serde::Deserialize)]
        struct Asks {
            model: String,
        }
        if (method, path) != ("POST", CALL) {
            return Some(format!("saarthi: {method} {path} is not relayed to {}, only POST {CALL}", self.name));
        }
        match serde_json::from_slice::<Asks>(body) {
            Err(_) => Some("saarthi: the request names no model".into()),
            Ok(asks) if self.models.contains_key(&asks.model) => None,
            Ok(asks) => Some(format!("saarthi: {}", self.has_not(&asks.model))),
        }
    }

    pub fn url(&self) -> String {
        format!("{}{}", self.address, CALL.trim_start_matches("/v1"))
    }

    /// What a request goes with: the key, and of what the session said only how its body and its answer are written, as its
    /// person may have set more for a provider of this name.
    pub fn headers(&self, said: &[HttpHeader], key: &str) -> Result<HeaderMap> {
        let mut out = HeaderMap::new();
        for h in said {
            let name = HeaderName::from_bytes(h.name.as_bytes()).ok().filter(|n| *n == CONTENT_TYPE || *n == ACCEPT);
            if let (Some(name), Ok(value)) = (name, HeaderValue::from_bytes(&h.value)) {
                out.insert(name, value);
            }
        }
        out.insert(
            AUTHORIZATION,
            format!("Bearer {key}").parse().context("the account's key is not valid in a header")?,
        );
        out.insert(reqwest::header::ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        Ok(out)
    }

    /// What is said in place of an answer that is about the key, or leads elsewhere.
    pub fn instead(&self, status: reqwest::StatusCode, account: &str) -> Option<String> {
        if status.is_redirection() {
            return Some(format!(
                "saarthi: {} answered with another address, which the hub does not follow",
                self.name
            ));
        }
        matches!(status.as_u16(), 401 | 403).then(|| {
            format!(
                "saarthi: {} does not take the key of the account {account}: whoever added it has to look at it",
                self.name
            )
        })
    }
}

/// What of an answer's head goes back to a session.
pub fn comes_back(name: &str) -> bool {
    matches!(name, "content-type" | "retry-after" | "x-request-id" | "x-should-retry")
}

/// Covers a key wherever it stands in what passes, in pieces that are cut anywhere: with as many letters, so that what is around
/// it stays what it was.
pub struct Cover {
    key: Vec<u8>,
    held: Vec<u8>,
}

impl Cover {
    pub fn new(key: &str) -> Self {
        Self { key: key.as_bytes().to_vec(), held: Vec::new() }
    }

    /// What can go on of what came: all but what may be the beginning of the key.
    pub fn take(&mut self, piece: &[u8]) -> Vec<u8> {
        self.held.extend_from_slice(piece);
        let n = self.key.len();
        let mut at = 0;
        while at + n <= self.held.len() {
            if self.held[at..at + n] == self.key[..] {
                self.held[at..at + n].fill(b'*');
                at += n;
            } else {
                at += 1;
            }
        }
        let most = (n - 1).min(self.held.len());
        let keep = (1..=most).rev().find(|k| self.held.ends_with(&self.key[..*k])).unwrap_or(0);
        let rest = self.held.split_off(self.held.len() - keep);
        std::mem::replace(&mut self.held, rest)
    }

    pub fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }
}

/// Asks servers of one's own: no proxy of the environment's sees the key, and nothing is followed.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .expect("a client of defaults")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const FILE: &str = r#"
        [qwen]
        address = "http://127.0.0.1:8767/v1/"
        [qwen.models.qwen4-35b-a3b]
        context = 1048576
        output = 32768
        efforts = { off = "none", high = "high", low = "low" }
    "#;

    #[test]
    fn a_file_says_where_a_server_is_and_a_key_goes_nowhere_that_others_can_read_it() {
        let all = Servers::parse(FILE).unwrap();
        let qwen = all.get("qwen").unwrap();
        assert_eq!(qwen.url(), "http://127.0.0.1:8767/v1/chat/completions");
        assert_eq!(qwen.models()[0].efforts, ["off", "low", "high"]);
        assert!(qwen.has("qwen4-35b-a3b") && qwen.has("qwen/qwen4-35b-a3b") && !qwen.has("qwen/x"));
        for good in [
            "https://models.example/v1",
            "http://100.70.1.2:1/v1",
            "http://spirit.tail1.ts.net:8766/v1",
            "http://[::1]:1/v1",
        ] {
            address(good).unwrap();
        }
        for bad in [
            "http://models.example/v1",
            "http://192.168.1.2/v1",
            "http://100.128.0.1/v1",
            "http://evil-ts.net/v1",
            "http://localhost.example/v1",
            "https://me:pass@models.example/v1",
            "https://models.example/v1?key=x",
            "unix:/run/x",
            "8767",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
        for (was, is) in
            [("[qwen", "[openai"), ("[qwen", "[local"), ("high = \"high\"", "most = \"x\""), ("context", "contest")]
        {
            assert!(Servers::parse(&FILE.replace(was, is)).is_err(), "{is}");
        }
        assert!(all.offers("anthropic").is_ok() && all.offers("qwen").is_ok());
        assert!(all.offers("openai").unwrap_err().contains("not offered yet"));
        assert!(all.offers("llama").unwrap_err().contains("--model-servers"));
    }

    #[test]
    fn one_call_goes_through_for_a_model_that_is_there_and_with_nothing_of_the_persons() {
        let all = Servers::parse(FILE).unwrap();
        let qwen = all.get("qwen").unwrap();
        let body = br#"{"model":"qwen4-35b-a3b","messages":[]}"#;
        assert_eq!(qwen.refuses("POST", "/v1/chat/completions", body), None);
        for (method, path, body) in [
            ("GET", "/v1/chat/completions", &body[..]),
            ("POST", "/v1/completions", body),
            ("POST", "/v1/chat/completions?x=1", body),
            ("POST", "/v1/chat/completions/../../sleep", body),
            ("POST", "/v1/chat/completions", br#"{"model":"other"}"#),
            ("POST", "/v1/chat/completions", b"{}"),
            ("POST", "/v1/chat/completions", br#"{"model":"other","model":"qwen4-35b-a3b"}"#),
        ] {
            assert!(qwen.refuses(method, path, body).is_some(), "{method} {path}");
        }
        let said = |name: &str| HttpHeader { name: name.into(), value: b"theirs".to_vec() };
        let sent = qwen.headers(&["authorization", "x-mine", "accept", "cookie"].map(said), "k").unwrap();
        assert_eq!((sent["authorization"].to_str().unwrap(), sent["accept"].to_str().unwrap()), ("Bearer k", "theirs"));
        assert_eq!(sent.len(), 3);
    }

    #[test]
    fn a_key_is_covered_in_pieces_cut_anywhere() {
        let text = b"a sk-sk-key and sk-key, and s";
        for cut in 1..text.len() {
            let mut cover = Cover::new("sk-key");
            let mut out: Vec<u8> = text.chunks(cut).flat_map(|p| cover.take(p)).collect();
            out.extend(cover.rest());
            assert_eq!(out, b"a sk-****** and ******, and s", "{cut}");
        }
    }
}
