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
use serde_json::{Value, json};
use url::Url;

use crate::spent::Usage;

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

/// A request that goes on to a server.
#[derive(Debug)]
pub struct Asked {
    /// As it was read here, so that the server can read it no other way.
    pub body: Vec<u8>,
    /// The most tokens that it lets its answers have.
    pub most: u64,
    /// What it took, of one whose answer does not come to say: by its length, but no more than its model reads.
    pub at_least: Usage,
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

    /// A session's request as it is passed on, or why it is not: it is another call, or for a model that is not in the file, or
    /// what it may take cannot be told, or the server would fetch something for it. Its use is asked for, whatever it says itself.
    pub fn takes(&self, method: &str, path: &str, body: &[u8]) -> Result<Asked, String> {
        // One that names two is refused, and not read as either.
        #[derive(serde::Deserialize)]
        struct Asks {
            model: String,
        }
        if (method, path) != ("POST", CALL) {
            return Err(format!("saarthi: {method} {path} is not relayed to {}, only POST {CALL}", self.name));
        }
        let unread = |e: serde_json::Error| format!("saarthi: the request cannot be read: {e}");
        let whole = without_halves(body);
        let mut said: Value = serde_json::from_slice(&whole).map_err(unread)?;
        if !said["model"].is_string() {
            return Err("saarthi: the request names no model".into());
        }
        let Asks { model } = serde_json::from_slice(&whole).map_err(unread)?;
        let Some(served) = self.models.get(&model) else {
            return Err(format!("saarthi: {}", self.has_not(&model)));
        };
        let number = |name: &str| match &said[name] {
            Value::Null => Ok(None),
            n => n.as_u64().map(Some).ok_or_else(|| format!("saarthi: {name} is no number of tokens or answers")),
        };
        let most = number("max_tokens")?.max(number("max_completion_tokens")?).unwrap_or(served.output);
        let most = most.saturating_mul(number("n")?.unwrap_or(1).max(1));
        fetches_nothing(&said["messages"], served.images).map_err(|why| format!("saarthi: {why}"))?;
        let all = said.as_object_mut().expect("it has a model");
        if all.get("stream") == Some(&json!(true)) {
            all.insert("stream_options".into(), json!({"include_usage": true}));
        } else {
            all.remove("stream_options");
        }
        let body = said.to_string().into_bytes();
        let input = (body.len() as u64 / 3).min(served.context);
        Ok(Asked { body, most, at_least: Usage { model, tokens: [input, 0, 0, 0, 0] } })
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

/// A request without the halves of letters that JavaScript writes when it has cut one in two (`\ud83d` alone), which no JSON has and
/// no server reads. Pi leaves them out itself where it looks for them.
fn without_halves(body: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    let half = |at: usize| {
        let hex = body.get(at..at + 6).filter(|h| h.starts_with(b"\\u"))?;
        u16::from_str_radix(std::str::from_utf8(&hex[2..]).ok()?, 16).ok().filter(|n| (0xd800..0xe000).contains(n))
    };
    let (mut out, mut from, mut at) = (Vec::new(), 0, 0);
    while let Some(next) = body[at..].iter().position(|b| *b == b'\\') {
        at += next;
        match half(at) {
            // What is escaped otherwise is two bytes at least, the second of which may be a stroke too.
            None => at = (at + 2).min(body.len()),
            Some(first) if first < 0xdc00 && half(at + 6).is_some_and(|n| n >= 0xdc00) => at += 12,
            Some(_) => {
                out.extend_from_slice(&body[from..at]);
                at += 6;
                from = at;
            }
        }
    }
    if from == 0 {
        return body.into();
    }
    out.extend_from_slice(&body[from..]);
    out.into()
}

/// Whether messages are words, and pictures that they bring themselves: an address in them would be fetched by the server, which
/// reaches what a session in a sandbox does not.
fn fetches_nothing(messages: &Value, pictures: bool) -> Result<(), &'static str> {
    const ODD: &str = "a message is of text, and of pictures where the model takes them";
    let messages = match messages {
        Value::Null => return Ok(()),
        Value::Array(all) => all,
        _ => return Err(ODD),
    };
    for m in messages {
        let parts = match &m["content"] {
            Value::Null | Value::String(_) => continue,
            Value::Array(parts) => parts,
            _ => return Err(ODD),
        };
        for part in parts {
            match part["type"].as_str() {
                Some("text" | "refusal") => {}
                Some("image_url") if !pictures => return Err("this model takes no pictures"),
                Some("image_url") if part["image_url"]["url"].as_str().is_some_and(|u| u.starts_with("data:")) => {}
                Some("image_url") => return Err("a picture goes in the request itself, and not by an address"),
                _ => return Err(ODD),
            }
        }
    }
    Ok(())
}

/// What of an answer's head goes back to a session.
pub fn comes_back(name: &str) -> bool {
    matches!(name, "content-type" | "retry-after" | "x-request-id" | "x-should-retry")
}

/// Covers a key wherever it stands in what passes, in pieces that are cut anywhere: with as many letters, so that what is around
/// it stays what it was. As it is, with any of its letters escaped as JSON has them, and in base64.
pub struct Cover {
    /// Each a way in which it is written: for each letter, how that may be.
    ways: Vec<Vec<Vec<Vec<u8>>>>,
    held: Vec<u8>,
}

/// Of base64 a shorter piece than this may be anything.
const BASE64_LEAST: usize = 8;

/// How a way of writing stands at the beginning of something.
enum Stands {
    /// So long.
    Whole(usize),
    /// It may, as far as there is something.
    Maybe,
    No,
}

fn stands(way: &[Vec<Vec<u8>>], text: &[u8]) -> Stands {
    let mut at = 0;
    for letter in way {
        let rest = &text[at..];
        match letter.iter().find(|w| rest.starts_with(w)) {
            Some(written) => at += written.len(),
            None if letter.iter().any(|w| w.starts_with(rest)) => return Stands::Maybe,
            None => return Stands::No,
        }
    }
    Stands::Whole(at)
}

impl Cover {
    pub fn new(key: &str) -> Self {
        use base64::Engine;
        let escaped = |b: &u8| {
            let mut all = vec![vec![*b], format!("\\u{b:04x}").into(), format!("\\u{b:04X}").into()];
            all.extend(matches!(b, b'/' | b'"' | b'\\').then(|| vec![b'\\', *b]));
            all
        };
        let mut ways = vec![key.bytes().map(|b| escaped(&b)).collect()];
        // By where in three bytes it begins, without the letters that what is around it has a part in.
        for before in 0..3 {
            let text = [&vec![0; before][..], key.as_bytes()].concat();
            let all = base64::engine::general_purpose::STANDARD_NO_PAD.encode(&text);
            let its = &all.as_bytes()[(before * 8).div_ceil(6)..text.len() * 8 / 6];
            let either = |b: &u8| match b {
                b'+' => vec![b"+".to_vec(), b"-".to_vec()],
                b'/' => vec![b"/".to_vec(), b"_".to_vec(), b"\\/".to_vec()],
                b => vec![vec![*b]],
            };
            if its.len() >= BASE64_LEAST {
                ways.push(its.iter().map(either).collect());
            }
        }
        Self { ways, held: Vec::new() }
    }

    /// What can go on of what came: all but what may be the beginning of the key.
    pub fn take(&mut self, piece: &[u8]) -> Vec<u8> {
        self.held.extend_from_slice(piece);
        let mut at = 0;
        while at < self.held.len() {
            let (mut whole, mut maybe) = (0, false);
            for way in &self.ways {
                match stands(way, &self.held[at..]) {
                    Stands::Whole(n) => whole = whole.max(n),
                    Stands::Maybe => maybe = true,
                    Stands::No => {}
                }
            }
            if whole > 0 {
                self.held[at..at + whole].fill(b'*');
                at += whole;
            } else if maybe {
                break;
            } else {
                at += 1;
            }
        }
        let rest = self.held.split_off(at);
        std::mem::replace(&mut self.held, rest)
    }

    pub fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.held)
    }

    /// Whether the key stands in this.
    pub fn finds(mut self, text: &[u8]) -> bool {
        self.take(text).iter().zip(text).any(|(is, was)| is != was)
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
        qwen.takes("POST", "/v1/chat/completions", body).unwrap();
        for (method, path, body) in [
            ("GET", "/v1/chat/completions", &body[..]),
            ("POST", "/v1/completions", body),
            ("POST", "/v1/chat/completions?x=1", body),
            ("POST", "/v1/chat/completions/../../sleep", body),
            ("POST", "/v1/chat/completions", br#"{"model":"other"}"#),
            ("POST", "/v1/chat/completions", b"{}"),
            ("POST", "/v1/chat/completions", br#"{"model":"other","model":"qwen4-35b-a3b"}"#),
        ] {
            assert!(qwen.takes(method, path, body).is_err(), "{method} {path}");
        }
        let said = |name: &str| HttpHeader { name: name.into(), value: b"theirs".to_vec() };
        let sent = qwen.headers(&["authorization", "x-mine", "accept", "cookie"].map(said), "k").unwrap();
        assert_eq!((sent["authorization"].to_str().unwrap(), sent["accept"].to_str().unwrap()), ("Bearer k", "theirs"));
        assert_eq!(sent.len(), 3);
    }

    #[test]
    fn a_request_goes_on_as_it_was_read_and_with_its_use_asked_for() {
        let pictures = FILE.replace("output = 32768", "output = 32768\nimages = true");
        let (all, sees) = (Servers::parse(FILE).unwrap(), Servers::parse(&pictures).unwrap());
        let asks = |of: &Servers, more: Value| {
            let mut body = json!({"model": "qwen4-35b-a3b", "stream": true, "z": 1.0, "a": {"b": 1, "a": 2}});
            body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            of.get("qwen").unwrap().takes("POST", CALL, body.to_string().as_bytes())
        };
        // Whatever it says of that itself: of its use so far with each piece one would be taken for the last.
        for said in [json!({}), json!({"stream_options": {"include_usage": false, "continuous_usage_stats": true}})] {
            let body = String::from_utf8(asks(&all, said).unwrap().body).unwrap();
            assert!(body.ends_with(r#""stream_options":{"include_usage":true}}"#), "{body}");
            assert!(body.contains(r#""z":1.0,"a":{"b":1,"a":2}"#), "the rest as it was: {body}");
        }
        let whole = asks(&all, json!({"stream": false, "stream_options": {}})).unwrap();
        assert!(!String::from_utf8(whole.body).unwrap().contains("stream_options"));

        for (limits, most) in [
            (json!({}), 32768),
            (json!({"max_tokens": 5}), 5),
            (json!({"max_tokens": 1, "max_completion_tokens": 900}), 900),
            (json!({"max_tokens": 900, "max_completion_tokens": null}), 900),
            (json!({"max_tokens": 10, "n": 64}), 640),
        ] {
            assert_eq!(asks(&all, limits.clone()).unwrap().most, most, "{limits}");
        }
        for odd in [json!({"max_tokens": "9"}), json!({"max_completion_tokens": -1}), json!({"n": 1.5})] {
            assert!(asks(&all, odd.clone()).is_err(), "{odd}");
        }
        // What it took by its length, and never more than the model reads.
        let long = |n: usize| asks(&all, json!({"messages": [{"role": "user", "content": "x".repeat(n)}]})).unwrap();
        assert!((1000..1100).contains(&long(3000).at_least.tokens[0]));
        assert_eq!(long(4 << 20).at_least.tokens[0], 1048576);

        let shows = |of: &Servers, part: Value| {
            asks(of, json!({"messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}, part]}]}))
        };
        let by = |url: &str| json!({"type": "image_url", "image_url": {"url": url}});
        shows(&sees, by("data:image/png;base64,AA")).unwrap();
        assert!(shows(&all, by("data:image/png;base64,AA")).unwrap_err().contains("no pictures"));
        for odd in [
            by("http://169.254.169.254/latest"),
            by(" data:x"),
            by("file:///etc/passwd"),
            json!({"type": "image_url", "image_url": "http://x"}),
            json!({"image_url": "http://x"}),
            json!({"type": "video_url", "video_url": {"url": "http://x"}}),
        ] {
            assert!(shows(&sees, odd.clone()).is_err(), "{odd}");
        }
        assert!(asks(&sees, json!({"messages": {"0": {}}})).is_err());
        assert!(asks(&sees, json!({"messages": [{"role": "user", "content": {"type": "x"}}]})).is_err());
        // Of a letter that was cut in two what is left is no letter, and the rest goes on.
        let halves = r#"{"model":"qwen4-35b-a3b","messages":[{"role":"user","content":"a \ud83d b \ude00\ud83d\ude00 \\ud83d \ud83d"}]}"#;
        let one =
            String::from_utf8(all.get("qwen").unwrap().takes("POST", CALL, halves.as_bytes()).unwrap().body).unwrap();
        assert!(one.contains(r#""a  b 😀 \\ud83d ""#), "{one}");
        for (odd, why) in
            [(r#"{"model":"qwen4-35b-a3b""#, "cannot be read"), ("{}", "names no model"), ("[]", "names no model")]
        {
            let e = all.get("qwen").unwrap().takes("POST", CALL, odd.as_bytes()).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
        // Of two by one name the server is told of the one that was looked at.
        let twice = br#"{"model":"qwen4-35b-a3b","n":1,"n":64}"#;
        let one = all.get("qwen").unwrap().takes("POST", CALL, twice).unwrap();
        assert_eq!((one.most, String::from_utf8(one.body).unwrap().matches("\"n\"").count()), (64 * 32768, 1));
    }

    #[test]
    fn a_key_is_covered_as_json_and_base64_write_it() {
        use base64::Engine;
        let key = "sk-a/b+key_1234567";
        let covers = |text: &str| {
            let all: Vec<String> = (1..text.len())
                .map(|cut| {
                    let mut cover = Cover::new(key);
                    let mut out: Vec<u8> = text.as_bytes().chunks(cut).flat_map(|p| cover.take(p)).collect();
                    out.extend(cover.rest());
                    String::from_utf8(out).unwrap()
                })
                .collect();
            assert!(all.iter().all(|one| *one == all[0] && one.len() == text.len()), "{text}: {all:?}");
            all[0].clone()
        };
        for written in [r"sk-a\/b+key_1234567", r"\u0073k-a\u002fb\u002Bkey_1234567"] {
            assert_eq!(covers(&format!("a \"{written}\" z")), format!("a \"{}\" z", "*".repeat(written.len())));
        }
        for around in ["", "a", "ab", "Bearer "] {
            for engine in [base64::engine::general_purpose::STANDARD, base64::engine::general_purpose::URL_SAFE] {
                let text = engine.encode(format!("{around}{key}:x"));
                let left = covers(&format!("({text})")).replace('*', "");
                assert!(left.len() <= text.len() + 2 - 22, "{around}: {text} {left}");
            }
        }
        assert_eq!(covers("nothing of it, but sk-a and c2stYQ"), "nothing of it, but sk-a and c2stYQ");
        assert!(Cover::new(key).finds(format!("x{key}").as_bytes()) && !Cover::new(key).finds(b"sk-a"));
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
