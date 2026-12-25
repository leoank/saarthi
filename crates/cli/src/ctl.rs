//! `saarthi ctl`: a command-line client of the hub's control service, for trying intervention
//! before the phone app exists and for scripts. A node is named by its name or its hub id.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{AnswerValue, Answers, Deny, Resolution, resolution};

#[derive(Subcommand)]
pub enum Admin {
    /// Print a one-time link that registers a passkey for a person on the admin page:
    /// single-use, for 24 hours. Open it in the browser that should hold the passkey.
    Enrol { person: String },
}

#[derive(Subcommand)]
pub enum Ctl {
    /// Every node the hub knows, connected or not.
    Nodes,
    /// Live sessions, or every session with `--all`.
    Sessions {
        #[arg(long)]
        all: bool,
        /// Only sessions this launched (`client:phone`), or, ending in `:`, every launcher of
        /// a kind (`node:` for those started at a machine).
        #[arg(long, default_value = "")]
        by: String,
        /// Only sessions with this label, `key=value`; repeatable, every one must match.
        #[arg(long = "label", value_parser = label)]
        labels: Vec<(String, String)>,
    },
    /// Open permission requests and questions.
    Pending,
    /// Print changes to nodes, sessions and pending requests until interrupted.
    Watch,
    /// Allow a held permission request.
    Allow { node: String, pending_id: String },
    /// Deny a held permission request; Claude sees the message.
    Deny {
        node: String,
        pending_id: String,
        #[arg(long, default_value = "")]
        message: String,
    },
    /// Answer a held question: `--answer "<question>=<answer>"` once per question, repeated
    /// for each label of a multi-select question.
    Answer {
        node: String,
        pending_id: String,
        #[arg(long = "answer", required = true)]
        answers: Vec<String>,
    },
    /// Send a prompt to a session.
    Prompt { node: String, session_id: String, text: String },
    /// Wait for a session's turn to end and print Claude's last reply; how it ended and its
    /// seq go to stderr (`stopped 1234`), the seq to pass as `--after` for the next turn.
    /// Without `--after`, the turn after the session's latest prompt.
    Wait {
        node: String,
        session_id: String,
        #[arg(long, default_value_t = 0)]
        after: u64,
        /// Give up after this many seconds, exiting 2; without it, wait as long as it takes.
        #[arg(long)]
        timeout: Option<u64>,
    },
    /// End a session's process: a wrapped or spawned one through the node, a bare one by
    /// SIGTERM.
    Kill { node: String, session_id: String },
    /// Start a headless session on a node, in a directory under one of its spawn roots;
    /// prints the new session's id. Without a prompt it starts idle, waiting for one.
    Spawn {
        node: String,
        cwd: String,
        #[arg(default_value = "")]
        prompt: String,
        /// Create the directory, and its missing parents, if it does not exist.
        #[arg(long)]
        create: bool,
        /// The model, as claude's `--model` takes it; claude's default when omitted.
        #[arg(long, default_value = "")]
        model: String,
        /// The permission mode, as claude's `--permission-mode` takes it (acceptEdits, plan,
        /// bypassPermissions, ...); the user's default when omitted.
        #[arg(long, default_value = "")]
        permission_mode: String,
        /// The node's launch profile, such as a sandbox (ADR-0038); the host when omitted.
        #[arg(long, default_value = "")]
        profile: String,
        #[command(flatten)]
        token: TokenChoice,
        /// A label for the session, `key=value`, returned with it and matched by
        /// `sessions --label`; repeatable.
        #[arg(long = "label", value_parser = label)]
        labels: Vec<(String, String)>,
    },
    /// Continue a finished session headless, in place; without a prompt it resumes idle.
    Resume {
        node: String,
        session_id: String,
        #[arg(default_value = "")]
        prompt: String,
        /// The model, as claude's `--model` takes it; claude's default when omitted.
        #[arg(long, default_value = "")]
        model: String,
        #[command(flatten)]
        token: TokenChoice,
    },
    /// Fork a session onto a machine, the same or another, in a directory under one of its
    /// spawn roots (ADR-0099): a new session with the conversation up to the end of its last
    /// finished turn, the paths moved to the new place and the project memory carried; prints the
    /// new id, and on stderr what the fork lacks and which memory files it took. Claude is told
    /// where it came from; tell it what else changed in its first prompt.
    Fork {
        node: String,
        session_id: String,
        to_node: String,
        cwd: String,
        #[arg(default_value = "")]
        prompt: String,
        /// Fork at this item, it included, by its id or its line's uuid. Inside a turn it cuts the
        /// turn there.
        #[arg(long)]
        at: Option<String>,
        /// Create the directory, and its missing parents, if it does not exist.
        #[arg(long)]
        create: bool,
        /// The model, as claude's `--model` takes it; the account's default when omitted.
        #[arg(long, default_value = "")]
        model: String,
        /// The target's launch profile (ADR-0038); the session's own when omitted, so that a fork of
        /// a sandboxed session is sandboxed too.
        #[arg(long)]
        profile: Option<String>,
        /// On the host, in no profile.
        #[arg(long, conflicts_with = "profile")]
        on_host: bool,
        /// Leave the project's memory behind, and the target's as it is.
        #[arg(long)]
        skip_memory: bool,
        #[command(flatten)]
        token: TokenChoice,
    },
    /// Label a session, any session, live or ended (ADR-0088): `key=value` to set, `--remove
    /// key` to take one off; prints its labels after.
    Label {
        node: String,
        session_id: String,
        #[arg(value_parser = label)]
        set: Vec<(String, String)>,
        #[arg(long)]
        remove: Vec<String>,
    },
    /// The rules that label every session under a directory (ADR-0088).
    LabelRules,
    /// Set a rule: every session in `dir` or under it gets these labels, unless it has the key
    /// already; the sessions the hub holds there now too. An admin's.
    LabelRule {
        id: String,
        dir: String,
        #[arg(value_parser = label, required = true)]
        labels: Vec<(String, String)>,
    },
    /// Remove a rule; the labels it gave stay.
    DeleteLabelRule { id: String },
    /// Usage and time over a period, grouped (ADR-0088): tokens by kind with the accounts and
    /// models that used them, sessions, turns (prompt to last answer), the time they took,
    /// and how long the agent worked on its own.
    Stats {
        /// `label:<key>` (`label:project`), `node`, `account`, `model`, `directory` or
        /// `launcher`.
        #[arg(long, default_value = "label:project")]
        by: String,
        /// How far back: `7d`, `12h`, a date `YYYY-MM-DD`, or `all`.
        #[arg(long, default_value = "30d")]
        since: String,
        /// Only sessions with this label, `key=value`; repeatable.
        #[arg(long = "label", value_parser = label)]
        labels: Vec<(String, String)>,
        /// Only this machine's sessions.
        #[arg(long)]
        node: Option<String>,
        /// Only this session (with `--node`); `--by account` splits it by the accounts that
        /// served it.
        #[arg(long, requires = "node")]
        session: Option<String>,
    },
    /// The named Claude tokens the hub holds (ADR-0039): expiry and the account's latest
    /// usage seen under each.
    Tokens,
    /// Set a Claude token's expiry by hand (`YYYY-MM-DD`), or `clear` it back to a year
    /// after the hub first saw the token.
    TokenExpiry { name: String, date: String },
    /// Set the model a session under a Claude token starts on when none is picked
    /// (ADR-0079): an alias such as `opus` or a model id, or `clear` for Claude Code's own.
    TokenModel { name: String, model: String },
    /// The policies the hub decides by (ADR-0081): where the bootstrap set comes from, and
    /// each stored policy with when and by whom it was set. `--full` prints their text.
    Policies {
        #[arg(long)]
        full: bool,
    },
    /// Store a policy under an id, from a file of Cedar text (`-` for stdin), replacing one
    /// stored under that id; refused when the set it makes does not fit the schema.
    SetPolicy { id: String, file: std::path::PathBuf },
    /// Remove a stored policy.
    DeletePolicy { id: String },
    /// Calls the hub's policies refused, newest first: when, who, what, on what, and why
    /// (the hub keeps the latest 10 000).
    Refusals {
        /// How many, at most 1000.
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// The hub's admin page (ADR-0082).
    #[command(subcommand)]
    Admin(Admin),
    /// Set the Claude token a node's spawned sessions run under when none is picked.
    DefaultToken {
        node: String,
        #[arg(required_unless_present = "own_login")]
        name: Option<String>,
        /// The node's own login instead of a token.
        #[arg(long, conflicts_with = "name")]
        own_login: bool,
    },
    /// Past and live sessions, newest first: id, start, directory and first prompt.
    History {
        /// Only this node's sessions.
        #[arg(long)]
        node: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: u32,
        /// Only sessions this launched (`client:phone`), or, ending in `:`, every launcher of
        /// a kind (`node:` for those started at a machine).
        #[arg(long, default_value = "")]
        by: String,
        /// Only sessions with this label, `key=value`; repeatable.
        #[arg(long = "label", value_parser = label)]
        labels: Vec<(String, String)>,
    },
    /// Switch a node's keep-awake hold on or off.
    KeepAwake {
        node: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Switch a session's permission mode (phase PHS-20261209-gmam6v item 18): a spawned one
    /// at once, one under `saarthi run` by Shift+Tab at its terminal.
    Mode {
        node: String,
        session_id: String,
        #[arg(value_parser = ["default", "acceptEdits", "plan", "auto", "bypassPermissions"])]
        mode: String,
    },
    /// Move a session to another of the hub's Claude tokens (ADR-0086): a running one from its
    /// next API request, with no restart; an ended one from its next resume. Only a session
    /// under one of the hub's tokens can move while it runs.
    SwitchAccount { node: String, session_id: String, claude_token: String },
    /// A session's background shells (phase PHS-20261209-gmam6v item 17): listed; with an id,
    /// the end of what one wrote; with `--stop`, stopped.
    Bg {
        node: String,
        session_id: String,
        task_id: Option<String>,
        #[arg(long, requires = "task_id")]
        stop: bool,
    },
    /// Interrupt a session's turn, optionally typing a prompt after it.
    Interrupt {
        node: String,
        session_id: String,
        #[arg(long)]
        then: Option<String>,
    },
    /// Hand the hub to a phone: a QR code of a `saarthi://pair` link holding the hub's
    /// address, the phone's client token and, if given, a tailnet auth key for the app's own
    /// tailnet identity (ADR-0016). Scan it with the phone's camera; the app opens it and
    /// asks before adding the hub. The code holds secrets: show it only to your phone.
    Pair {
        /// A file holding the client token the phone is to use: one of the hub's
        /// `--client-tokens`, not this client's own, so each keeps its own name.
        #[arg(long)]
        phone_token_file: PathBuf,
        /// The hub's address as the phone reaches it; this client's hub by default.
        #[arg(long)]
        address: Option<String>,
        /// The hub's name in the app.
        #[arg(long, default_value = "")]
        name: String,
        /// A file holding a tailnet auth key, for the app to join the hub's tailnet itself.
        #[arg(long)]
        tailnet_key_file: Option<PathBuf>,
        /// Also print the link as text, to paste in the app's Settings.
        #[arg(long)]
        link: bool,
    },
    /// A GET to one of a node's local services through the hub (ADR-0052): the status and
    /// headers to stderr, the body to stdout as it arrives (an event stream until Ctrl-C).
    Service {
        node: String,
        service: String,
        #[arg(default_value = "/")]
        path: String,
        /// A request header, `name: value`; repeatable.
        #[arg(long = "header", short = 'H')]
        headers: Vec<String>,
    },
}

fn read_secret(path: &Path) -> Result<String> {
    let s = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let s = s.trim().to_string();
    if s.is_empty() {
        bail!("{} is empty", path.display());
    }
    Ok(s)
}

/// The `saarthi://pair` link the app opens: each value percent-encoded.
pub fn pair_link(name: &str, address: &str, token: &str, tailnet_key: Option<&str>) -> String {
    fn enc(s: &str) -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    }
    let mut link = format!("saarthi://pair?v=1&address={}&token={}", enc(address), enc(token));
    if !name.is_empty() {
        link.push_str(&format!("&name={}", enc(name)));
    }
    if let Some(key) = tailnet_key {
        link.push_str(&format!("&tailnet_key={}", enc(key)));
    }
    link
}

/// `saarthi ctl pair`: checks the phone's token against the hub, then prints the QR code.
async fn pair(
    route: &crate::route::Route,
    token_file: &Path,
    address: Option<String>,
    name: &str,
    key_file: Option<&Path>,
    show: bool,
) -> Result<()> {
    let token = read_secret(token_file)?;
    let key = key_file.map(read_secret).transpose()?;
    let hub = route.address.as_str();
    let address = address.unwrap_or_else(|| hub.to_string());
    // The phone's token, tried from here: a wrong one is better found now than on the phone.
    let check = async {
        let mut c = route.client(&token).await?;
        c.list_nodes(ListNodesRequest {}).await?;
        anyhow::Ok(())
    };
    match tokio::time::timeout(std::time::Duration::from_secs(10), check).await {
        Ok(Ok(())) => eprintln!("The hub at {hub} takes this token."),
        Ok(Err(e)) => bail!("the hub at {hub} refused the phone's token: {e:#}"),
        Err(_) => eprintln!("warning: the hub at {hub} did not answer in 10 s; the token is not checked"),
    }
    if ["127.", "localhost", "[::1]"].iter().any(|l| address.contains(l)) {
        eprintln!("warning: {address} is this machine's own address; pass --address with one the phone reaches");
    }
    let link = pair_link(name, &address, &token, key.as_deref());
    let code = qrcode::QrCode::new(link.as_bytes()).context("making the QR code")?;
    // Light modules as blocks, for a terminal with a dark background.
    let art = code
        .render::<qrcode::render::unicode::Dense1x2>()
        .dark_color(qrcode::render::unicode::Dense1x2::Light)
        .light_color(qrcode::render::unicode::Dense1x2::Dark)
        .quiet_zone(true)
        .build();
    println!("{art}");
    eprintln!(
        "Scan this with the phone's camera and open it in saarthi. It holds the hub's token{}: show it to no one else.",
        if key.is_some() { " and a tailnet key" } else { "" }
    );
    if show {
        println!("{link}");
    }
    Ok(())
}

/// Which Claude credential a spawn or resume runs under (ADR-0039).
#[derive(Debug, clap::Args)]
pub struct TokenChoice {
    /// A named Claude token the hub holds (`saarthi ctl tokens`). Without it a spawn runs
    /// under the node's default token and a resume under the session's last.
    #[arg(long)]
    claude_token: Option<String>,
    /// The node's own login, not a token.
    #[arg(long, conflicts_with = "claude_token")]
    own_login: bool,
}

impl TokenChoice {
    fn pick(self) -> Option<String> {
        if self.own_login { Some(String::new()) } else { self.claude_token }
    }
}

/// A Unix time in milliseconds as a UTC date.
fn date(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms).map(|t| t.strftime("%Y-%m-%d").to_string()).unwrap_or_else(|_| ms.to_string())
}

/// The hub's control service as this client: the crate apps use too (phase item 14).
pub(crate) use saarthi_client::Client;

/// `ctl.toml` in the saarthi config directory: the hub and the token file, so neither has to
/// be given on every call. A flag or its environment variable wins over the file.
#[derive(Debug, Default, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The hub on this machine's own network, for `--direct`.
    pub hub: Option<String>,
    pub token_file: Option<PathBuf>,
    /// The hub on its tailnet, reached through the CLI's own identity (ADR-0085); the hub's
    /// own default name and port when unset.
    pub tailnet_hub: Option<String>,
    /// The auth key the CLI's identity joins the tailnet with, the first time.
    pub tailnet_authkey_file: Option<PathBuf>,
    /// Always over this machine's own network, as `--direct`: for a hub with no tailnet.
    #[serde(default)]
    pub direct: bool,
}

/// The hub's address on its tailnet when `tailnet_hub` is not set: the name and port the hub
/// serves its tailnets under by default.
pub const TAILNET_HUB: &str = "http://saarthi-hub:7700";

/// `$XDG_CONFIG_HOME/saarthi/ctl.toml`, else `~/.config/saarthi/ctl.toml`, on macOS too, beside
/// the token files the guide puts in `~/.config/saarthi`.
pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("saarthi/ctl.toml"))
}

impl Config {
    /// The file at `path`, or an empty config when there is none.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("reading {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// The way to the hub and the token file from the flags (or their environment
    /// variables), else from this file; `~/` in a file's path is the home directory. By
    /// default through the tailnet (`tailnet_hub`), with `direct` over this machine's network
    /// (`hub`); `--hub` names the address either way.
    pub fn resolve(
        self,
        hub: Option<String>,
        token_file: Option<PathBuf>,
        direct: bool,
        path: &Path,
    ) -> Result<(crate::route::Route, PathBuf)> {
        let missing =
            |what: &str, key: &str| anyhow::anyhow!("no {what}: pass --{what}, or set `{key}` in {}", path.display());
        let home = |p: PathBuf| match (p.strip_prefix("~"), std::env::var_os("HOME")) {
            (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
            _ => p,
        };
        let route = if direct || self.direct {
            let address = hub.or(self.hub).ok_or_else(|| missing("hub", "hub"))?;
            crate::route::Route { address, via: crate::route::Via::Direct }
        } else {
            let address = hub.or(self.tailnet_hub).unwrap_or_else(|| TAILNET_HUB.to_string());
            // The node's key on this machine, as the guide puts it, when none is named.
            let key = self
                .tailnet_authkey_file
                .map(home)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/saarthi/tailnet-authkey")));
            crate::route::Route { address, via: crate::route::Via::Agent(key) }
        };
        let token_file = home(token_file.or(self.token_file).ok_or_else(|| missing("token-file", "token_file"))?);
        Ok((route, token_file))
    }
}

pub async fn run(route: &crate::route::Route, token: &str, cmd: Ctl) -> Result<()> {
    if let Ctl::Pair { phone_token_file, address, name, tailnet_key_file, link } = cmd {
        return pair(route, &phone_token_file, address, &name, tailnet_key_file.as_deref(), link).await;
    }
    let mut c = route.client(token).await?;
    match cmd {
        Ctl::Nodes => {
            let r = c.list_nodes(ListNodesRequest {}).await?;
            for n in r.into_inner().nodes {
                let state = if n.connected { "connected" } else { "offline" };
                let roots = if n.spawn_roots.is_empty() {
                    String::new()
                } else {
                    format!("  spawn: {}", n.spawn_roots.join(", "))
                };
                let profiles = if n.profiles.is_empty() {
                    String::new()
                } else {
                    let names: Vec<_> = n.profiles.iter().map(|p| p.name.as_str()).collect();
                    format!("  profiles: {}", names.join(", "))
                };
                let token = if n.default_claude_token.is_empty() {
                    String::new()
                } else {
                    format!("  default token: {}", n.default_claude_token)
                };
                let services = if n.services.is_empty() {
                    String::new()
                } else {
                    format!("  services: {}", n.services.join(", "))
                };
                let tailnet = if n.tailnet.is_empty() {
                    String::new()
                } else {
                    format!("  tailnet {}: {}", n.tailnet, n.tailnet_peer)
                };
                // A node embedded in an app (phase item 16), apart from a person's machine.
                let app = n.app.strip_prefix("client:").map(|a| format!("  app: {a}")).unwrap_or_default();
                println!(
                    "{}  {}  {}  {state}{app}{roots}{profiles}{services}{token}{tailnet}",
                    n.id, n.name, n.version
                );
            }
        }
        Ctl::Sessions { all, by, labels } => {
            let req = ListSessionsRequest {
                node_id: String::new(),
                include_ended: all,
                labels: labels.into_iter().collect(),
                launched_by: by,
            };
            let r = c.list_sessions(req).await?;
            for s in r.into_inner().sessions {
                let ended = if s.ended_ms.is_some() { "  ended" } else { "" };
                println!(
                    "{}  {}  pid {}  {}  {}  {}{ended}",
                    s.node_id,
                    s.id,
                    s.pid,
                    s.status().as_str_name(),
                    s.launched_by,
                    s.cwd
                );
            }
        }
        Ctl::Pending => {
            let r = c.list_pending(ListPendingRequest {}).await?;
            for p in r.into_inner().pending {
                let q = p.request.unwrap_or_default();
                println!(
                    "{}  {}  {}  {}  {}  {}",
                    p.node_id,
                    q.id,
                    q.session_id,
                    q.kind().as_str_name(),
                    q.tool_name,
                    q.tool_input_json
                );
            }
        }
        Ctl::Watch => {
            let mut s = c.watch(WatchRequest::default()).await?.into_inner();
            while let Some(u) = s.message().await? {
                println!("{:?}", u.body);
            }
        }
        Ctl::Allow { node, pending_id } => {
            let d = resolution::Decision::Allow(Default::default());
            resolve(&mut c, &node, pending_id, d).await?;
        }
        Ctl::Deny { node, pending_id, message } => {
            let d = resolution::Decision::Deny(Deny { message });
            resolve(&mut c, &node, pending_id, d).await?;
        }
        Ctl::Answer { node, pending_id, answers } => {
            let mut map: HashMap<String, AnswerValue> = HashMap::new();
            for a in answers {
                let Some((q, v)) = a.split_once('=') else {
                    bail!("an answer is \"<question>=<answer>\", got {a:?}");
                };
                map.entry(q.to_string()).or_default().values.push(v.to_string());
            }
            let d = resolution::Decision::Answers(Answers { answers: map });
            resolve(&mut c, &node, pending_id, d).await?;
        }
        Ctl::Wait { node, session_id, after, timeout } => {
            let node_id = c.node_id(&node).await?;
            let until = timeout.map(|s| std::time::Instant::now() + std::time::Duration::from_secs(s));
            let mut after_seq = after;
            loop {
                let left = until.map(|u| u.saturating_duration_since(std::time::Instant::now()).as_secs());
                if left == Some(0) {
                    std::process::exit(2);
                }
                let timeout_s = left.unwrap_or(300).min(300) as u32;
                let req =
                    AwaitTurnRequest { node_id: node_id.clone(), session_id: session_id.clone(), after_seq, timeout_s };
                let r = c.await_turn(req).await?.into_inner();
                if r.done {
                    if !r.reply.is_empty() {
                        println!("{}", r.reply);
                    }
                    if !r.error.is_empty() {
                        eprintln!("{}", r.error);
                    }
                    eprintln!("{} {}", r.end, r.seq);
                    break;
                }
                after_seq = r.seq;
            }
        }
        Ctl::Prompt { node, session_id, text } => {
            let node_id = c.node_id(&node).await?;
            let req = PromptRequest { node_id, session_id, text, attachments: Vec::new(), queue: false };
            let r = c.prompt(req).await?.into_inner();
            report(r)?;
        }
        Ctl::Kill { node, session_id } => {
            let node_id = c.node_id(&node).await?;
            let req = KillRequest { node_id, session_id };
            report(c.kill(req).await?.into_inner())?;
        }
        Ctl::Spawn { node, cwd, prompt, create, model, permission_mode, profile, token, labels } => {
            let node_id = c.node_id(&node).await?;
            let req = SpawnRequest {
                node_id,
                cwd,
                prompt,
                model,
                create,
                permission_mode,
                profile,
                claude_token: token.pick(),
                labels: labels.into_iter().collect(),
            };
            let r = c.spawn(req).await?.into_inner();
            if !r.ok {
                bail!("refused: {}", r.error);
            }
            println!("{}", r.session_id);
        }
        Ctl::Resume { node, session_id, prompt, model, token } => {
            let node_id = c.node_id(&node).await?;
            let req = ResumeRequest { node_id, session_id, prompt, model, claude_token: token.pick() };
            report(c.resume(req).await?.into_inner())?;
        }
        Ctl::Fork {
            node,
            session_id,
            to_node,
            cwd,
            prompt,
            at,
            create,
            model,
            profile,
            on_host,
            skip_memory,
            token,
        } => {
            let req = ForkRequest {
                node_id: c.node_id(&node).await?,
                session_id,
                to_node_id: c.node_id(&to_node).await?,
                cwd,
                create,
                prompt,
                model,
                claude_token: token.pick(),
                at,
                profile: if on_host { Some(String::new()) } else { profile },
                skip_memory,
            };
            let r = c.fork(req).await?.into_inner();
            if !r.ok {
                bail!("the node refused: {}", r.error);
            }
            if !r.note.is_empty() {
                eprintln!("{}", r.note);
            }
            for (what, files) in [("added", r.memory_added), ("kept", r.memory_kept)] {
                if !files.is_empty() {
                    eprintln!("memory {what}: {}", files.join(", "));
                }
            }
            println!("{}", r.session_id);
        }
        Ctl::Label { node, session_id, set, remove } => {
            let node_id = c.node_id(&node).await?;
            let r = c
                .set_labels(SetLabelsRequest { node_id, session_id, set: set.into_iter().collect(), remove })
                .await?
                .into_inner();
            println!("{}", if r.note.is_empty() { "(no labels)" } else { &r.note });
        }
        Ctl::LabelRules => {
            for r in c.list_label_rules(ListLabelRulesRequest {}).await?.into_inner().rules {
                println!("{}", rule_line(&r));
            }
        }
        Ctl::LabelRule { id, dir, labels } => {
            let r = c
                .set_label_rule(SetLabelRuleRequest { id, cwd_prefix: dir, labels: labels.into_iter().collect() })
                .await?
                .into_inner();
            eprintln!("labelled {} sessions already there", r.applied);
            for r in r.rules {
                println!("{}", rule_line(&r));
            }
        }
        Ctl::DeleteLabelRule { id } => {
            for r in c.delete_label_rule(DeleteLabelRuleRequest { id }).await?.into_inner().rules {
                println!("{}", rule_line(&r));
            }
        }
        Ctl::Stats { by, since, labels, node, session } => {
            let now = saarthi_node::outbox::now_ms();
            let since_ms = since_ms(&since, now)?;
            let node_id = match node {
                Some(n) => c.node_id(&n).await?,
                None => String::new(),
            };
            let req = StatsRequest {
                since_ms,
                until_ms: 0,
                group_by: by,
                labels: labels.into_iter().collect(),
                node_id,
                session_id: session.unwrap_or_default(),
            };
            let r = c.stats(req).await?.into_inner();
            print!("{}", stats_table(&r, &since));
        }
        Ctl::Tokens => {
            let r = c.list_claude_tokens(ListClaudeTokensRequest {}).await?;
            for t in r.into_inner().tokens {
                println!("{}", token_line(&t, saarthi_node::outbox::now_ms()));
            }
        }
        Ctl::TokenExpiry { name, date } => {
            let expires_ms = if date == "clear" {
                0
            } else {
                let d: jiff::civil::Date =
                    date.parse().with_context(|| format!("{date:?} is not a date (YYYY-MM-DD) or clear"))?;
                d.to_zoned(jiff::tz::TimeZone::UTC)?.timestamp().as_millisecond()
            };
            let req = SetClaudeTokenExpiryRequest { name, expires_ms };
            let r = c.set_claude_token_expiry(req).await?;
            for t in r.into_inner().tokens {
                println!("{}", token_line(&t, saarthi_node::outbox::now_ms()));
            }
        }
        Ctl::TokenModel { name, model } => {
            let model = if model == "clear" { String::new() } else { model };
            let req = SetClaudeTokenModelRequest { name, model };
            let r = c.set_claude_token_model(req).await?;
            for t in r.into_inner().tokens {
                println!("{}", token_line(&t, saarthi_node::outbox::now_ms()));
            }
        }
        Ctl::Policies { full } => {
            let r = c.list_policies(ListPoliciesRequest {}).await?.into_inner();
            print_policies(&r, full);
        }
        Ctl::SetPolicy { id, file } => {
            let text = if file.as_os_str() == "-" {
                std::io::read_to_string(std::io::stdin())?
            } else {
                std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?
            };
            let r = c.set_policy(SetPolicyRequest { id, text }).await?.into_inner();
            print_policies(&r, false);
        }
        Ctl::DeletePolicy { id } => {
            let r = c.delete_policy(DeletePolicyRequest { id }).await?.into_inner();
            print_policies(&r, false);
        }
        Ctl::Refusals { limit } => {
            let r = c.list_refusals(ListRefusalsRequest { before_id: 0, limit }).await?.into_inner();
            for f in r.refusals.iter().rev() {
                println!("{}", refusal_line(f));
            }
        }
        Ctl::Admin(Admin::Enrol { person }) => {
            let r = c.enrol_admin(EnrolAdminRequest { person }).await?.into_inner();
            let until = jiff::Timestamp::from_millisecond(r.expires_ms)
                .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default();
            println!("{}\n(one use, until {until})", r.link);
        }
        Ctl::DefaultToken { node, name, own_login: _ } => {
            let node_id = c.node_id(&node).await?;
            let req = SetDefaultClaudeTokenRequest { node_id, name: name.unwrap_or_default() };
            c.set_default_claude_token(req).await?;
        }
        Ctl::History { node, limit, by, labels } => {
            let node_id = match node {
                Some(n) => c.node_id(&n).await?,
                None => String::new(),
            };
            let req =
                HistoryRequest { node_id, before_ms: 0, limit, launched_by: by, labels: labels.into_iter().collect() };
            for h in c.history(req).await?.into_inner().sessions {
                let s = h.session.unwrap_or_default();
                let first = h.opening.iter().find_map(|e| first_prompt(&e.payload_json)).unwrap_or_default();
                let state = if s.ended_ms.is_some() { "ended" } else { "live" };
                println!("{}  {}  {}  {state}  {}  {first}", s.node_id, s.id, s.started_ms, s.cwd);
            }
        }
        Ctl::KeepAwake { node, state } => {
            let node_id = c.node_id(&node).await?;
            let req = SetKeepAwakeRequest { node_id, on: state == "on" };
            report(c.set_keep_awake(req).await?.into_inner())?;
        }
        Ctl::Interrupt { node, session_id, then } => {
            let node_id = c.node_id(&node).await?;
            let req = InterruptRequest { node_id, session_id, then_prompt: then };
            let r = c.interrupt(req).await?.into_inner();
            report(r)?;
        }
        Ctl::Bg { node, session_id, task_id: None, .. } => {
            let node_id = c.node_id(&node).await?;
            let req = ListSessionsRequest { node_id, include_ended: true, ..Default::default() };
            let sessions = c.list_sessions(req).await?.into_inner().sessions;
            let Some(s) = sessions.into_iter().find(|s| s.id == session_id) else {
                bail!("no such session on {node}");
            };
            for t in s.background_tasks {
                let what = if t.command.is_empty() { &t.description } else { &t.command };
                println!("{}  {}  {}  {what}", t.id, t.kind, t.status);
            }
        }
        Ctl::Bg { node, session_id, task_id: Some(task_id), stop: true } => {
            let node_id = c.node_id(&node).await?;
            report(c.stop_task(StopTaskRequest { node_id, session_id, task_id }).await?.into_inner())?;
        }
        Ctl::Bg { node, session_id, task_id: Some(task_id), stop: false } => {
            let node_id = c.node_id(&node).await?;
            let r = c.task_output(TaskOutputRequest { node_id, session_id, task_id }).await?.into_inner();
            if r.truncated {
                eprintln!("(its last {} bytes)", r.output.len());
            }
            print!("{}", r.output);
        }
        Ctl::Mode { node, session_id, mode } => {
            let node_id = c.node_id(&node).await?;
            let r = c.set_permission_mode(SetPermissionModeRequest { node_id, session_id, mode }).await?.into_inner();
            report(r)?;
        }
        Ctl::SwitchAccount { node, session_id, claude_token } => {
            let node_id = c.node_id(&node).await?;
            let r = c.switch_account(SwitchAccountRequest { node_id, session_id, claude_token }).await?.into_inner();
            report(r)?;
        }
        Ctl::Pair { .. } => unreachable!("pairing is handled before connecting"),
        Ctl::Service { node, service, path, headers } => {
            use std::io::Write;
            let node_id = c.node_id(&node).await?;
            let headers = headers
                .iter()
                .map(|h| match h.split_once(':') {
                    Some((n, v)) => Ok(saarthi_proto::node::v2::HttpHeader {
                        name: n.trim().to_string(),
                        value: v.trim().as_bytes().to_vec(),
                    }),
                    None => bail!("a header is `name: value`, not {h:?}"),
                })
                .collect::<Result<Vec<_>>>()?;
            let head = saarthi_proto::node::v2::ServiceRequestHead {
                service,
                method: "GET".into(),
                path,
                headers,
                has_body: false,
            };
            let first = ServiceRequestPart { node_id, head: Some(head), body: Vec::new() };
            let mut stream = c.service_request(tokio_stream::iter([first])).await?.into_inner();
            let Some(head) = stream.message().await?.and_then(|m| m.head) else {
                bail!("the hub sent no answer");
            };
            eprintln!("{}", head.status);
            for h in &head.headers {
                eprintln!("{}: {}", h.name, String::from_utf8_lossy(&h.value));
            }
            let mut out = std::io::stdout().lock();
            while let Some(m) = stream.message().await? {
                out.write_all(&m.body)?;
                out.flush()?;
            }
            if !(200..300).contains(&head.status) {
                bail!("the service answered {}", head.status);
            }
        }
    }
    Ok(())
}

async fn resolve(c: &mut Client, node: &str, pending_id: String, decision: resolution::Decision) -> Result<()> {
    let node_id = c.node_id(node).await?;
    let req = ResolveRequest { node_id, resolution: Some(Resolution { pending_id, decision: Some(decision) }) };
    report(c.resolve(req).await?.into_inner())
}

/// `work  expires 2027-11-11 (set)  model opus  5h 4%  7d 36%  (2 min ago)`
fn token_line(t: &ClaudeToken, now_ms: i64) -> String {
    let set = if t.expiry_set { " (set)" } else { "" };
    let mut line = format!("{}  expires {}{set}", t.name, date(t.expires_ms));
    if !t.default_model.is_empty() {
        line += &format!("  model {}", t.default_model);
    }
    if t.usage_ms > 0 {
        let pct = |p: Option<f64>| p.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "-".into());
        let age = (now_ms - t.usage_ms).max(0) / 60_000;
        line += &format!("  5h {}  7d {}  ({age} min ago)", pct(t.five_hour_pct), pct(t.seven_day_pct));
    }
    line
}

fn report(r: CommandResponse) -> Result<()> {
    if !r.ok {
        bail!("the node refused: {}", r.error);
    }
    if r.note.is_empty() {
        println!("ok");
    } else {
        println!("ok: {}", r.note);
    }
    Ok(())
}

/// The typed text of a transcript `user` line, first line only, for a one-line listing;
/// the app's core reads these lines in full.
fn first_prompt(payload: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    // Text for the model, or a compaction's summary: neither is the person's.
    if v["isMeta"].as_bool().unwrap_or(false) || v["isCompactSummary"].as_bool().unwrap_or(false) {
        return None;
    }
    let text = v["message"]["content"].as_str()?.trim();
    (!text.is_empty() && !text.starts_with('<')).then(|| text.lines().next().unwrap_or(text).to_string())
}

/// The policies in force: the bootstrap set's source, then each stored one.
fn print_policies(r: &ListPoliciesResponse, full: bool) {
    println!("bootstrap  {}", r.bootstrap_source);
    if full {
        println!("{}", r.bootstrap.trim_end());
    }
    for p in &r.stored {
        println!("{}  set {} by {}", p.id, date(p.updated_ms), p.updated_by);
        if full {
            println!("{}", p.text.trim_end());
        }
    }
}

/// One refusal: when (UTC), who, what on what, and why unless it is the usual.
fn refusal_line(f: &Refusal) -> String {
    let when = jiff::Timestamp::from_millisecond(f.time_ms)
        .map(|t| t.strftime("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|_| f.time_ms.to_string());
    let why = if f.reason == "refused by the policies" { String::new() } else { format!("  ({})", f.reason) };
    format!("{when}  {}  {} on {}{why}", f.principal, f.action, f.resource)
}

/// A `key=value` label.
/// A label rule on one line: its id, directory and labels.
fn rule_line(r: &LabelRule) -> String {
    let labels: std::collections::BTreeMap<_, _> = r.labels.iter().collect();
    let labels: Vec<String> = labels.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{}  {}  {}", r.id, r.cwd_prefix, labels.join(" "))
}

/// The start of a period: `7d`, `12h`, `YYYY-MM-DD` (UTC), or `all` (0).
pub fn since_ms(s: &str, now_ms: i64) -> Result<i64> {
    if s == "all" {
        return Ok(0);
    }
    let unit =
        |suffix: char, ms: i64| s.strip_suffix(suffix).and_then(|n| n.parse::<i64>().ok()).map(|n| now_ms - n * ms);
    if let Some(at) = unit('d', 86_400_000).or_else(|| unit('h', 3_600_000)) {
        return Ok(at);
    }
    let d: jiff::civil::Date = s.parse().with_context(|| format!("{s:?}: give 7d, 12h, a date YYYY-MM-DD or all"))?;
    Ok(d.to_zoned(jiff::tz::TimeZone::UTC)?.timestamp().as_millisecond())
}

/// Tokens as people read them: 950, 12k, 4.2M, 1.8G.
pub fn amount(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.0}k", n as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}G", n as f64 / 1e9),
    }
}

/// A span as people read it: 45s, 12m, 3h 05m.
pub fn span(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        _ => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}

/// Each share of a split by output, the largest first: `mrclmb 80% · bodygram 20%`.
pub fn shares(splits: &[StatsSplit], total_output: u64) -> String {
    splits
        .iter()
        .take(3)
        .map(|s| {
            let out = s.tokens.as_ref().map(|t| t.output).unwrap_or(0);
            let pct = (out * 100).checked_div(total_output).unwrap_or(0);
            format!("{} {pct}%", if s.key.is_empty() { "?" } else { s.key.trim_start_matches("claude-") })
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The statistics as a table, a group a line and the total under them.
pub fn stats_table(r: &StatsResponse, since: &str) -> String {
    let mut out = format!("by {}, since {since}\n", r.group_by);
    let head = format!(
        "{:<28} {:>5} {:>6} {:>9} {:>10} {:>7} {:>7} {:>7}  {}\n",
        "", "sess", "turns", "active", "turn p50/90", "output", "in", "cached", "accounts · models"
    );
    out.push_str(&head);
    let line = |g: &StatsGroup, name: &str| {
        let t = g.tokens.unwrap_or_default();
        let mut name = name.to_string();
        if name.chars().count() > 28 {
            name =
                format!("…{}", name.chars().rev().take(27).collect::<Vec<_>>().into_iter().rev().collect::<String>());
        }
        format!(
            "{:<28} {:>5} {:>6} {:>9} {:>10} {:>7} {:>7} {:>7}  {} · {}\n",
            name,
            g.sessions,
            g.turns,
            span(g.active_ms),
            format!("{}/{}", span(g.turn_ms_p50), span(g.turn_ms_p90)),
            amount(t.output),
            amount(t.input + t.cache_write),
            amount(t.cache_read),
            shares(&g.by_account, t.output),
            shares(&g.by_model, t.output),
        )
    };
    for g in &r.groups {
        out.push_str(&line(g, if g.key.is_empty() { "(none)" } else { &g.key }));
    }
    if let Some(t) = &r.total {
        out.push_str(&line(t, "total"));
    }
    out
}

fn label(s: &str) -> Result<(String, String), String> {
    let (k, v) = s.split_once('=').ok_or("a label is key=value")?;
    Ok((k.to_string(), v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_amounts_and_the_stats_table_read_as_people_write_them() {
        let now = 1_800_000_000_000;
        assert_eq!(since_ms("7d", now).unwrap(), now - 7 * 86_400_000);
        assert_eq!(since_ms("12h", now).unwrap(), now - 12 * 3_600_000);
        assert_eq!(since_ms("all", now).unwrap(), 0);
        assert_eq!(since_ms("2026-12-01", now).unwrap(), 1_796_083_200_000);
        assert!(since_ms("soon", now).is_err());
        assert_eq!(
            [amount(950), amount(12_345), amount(4_200_000), amount(1_800_000_000)],
            ["950", "12k", "4.2M", "1.8G"]
        );
        assert_eq!([span(45_000), span(720_000), span(11_100_000)], ["45s", "12m", "3h 05m"]);
        let split = |k: &str, out: u64| StatsSplit {
            key: k.into(),
            messages: 1,
            tokens: Some(TokenCounts { output: out, ..Default::default() }),
        };
        let g = StatsGroup {
            key: "saarthi".into(),
            sessions: 2,
            turns: 5,
            active_ms: 3_900_000,
            turn_ms_p50: 120_000,
            turn_ms_p90: 600_000,
            tokens: Some(TokenCounts { input: 1_000, output: 40_000, cache_read: 2_000_000, cache_write: 9_000 }),
            by_account: vec![split("mrclmb", 30_000), split("bodygram", 10_000)],
            by_model: vec![split("claude-opus-5-5", 40_000)],
            ..Default::default()
        };
        let r = StatsResponse { groups: vec![g.clone()], total: Some(g), group_by: "label:project".into() };
        let table = stats_table(&r, "30d");
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(lines[0], "by label:project, since 30d");
        assert!(
            lines[2].starts_with("saarthi ") && lines[2].ends_with("mrclmb 75% · bodygram 25% · opus-5-5 100%"),
            "{table}"
        );
        assert!(
            lines[2].contains(" 1h 05m ") && lines[2].contains(" 2m/10m ") && lines[2].contains(" 40k "),
            "{table}"
        );
        assert!(lines[3].starts_with("total "));
    }

    #[test]
    fn a_pairing_link_carries_every_value_encoded() {
        let link = super::pair_link("My hub", "http://saarthi-hub:7700", "t+/=", Some("tskey-auth-k"));
        assert_eq!(
            link,
            "saarthi://pair?v=1&address=http%3A%2F%2Fsaarthi-hub%3A7700&token=t%2B%2F%3D&name=My%20hub&tailnet_key=tskey-auth-k"
        );
        assert!(!super::pair_link("", "a", "b", None).contains("name="));
    }

    #[test]
    fn config_fills_what_the_flags_leave_out() {
        use crate::route::Via;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ctl.toml");
        std::fs::write(&path, "hub = \"http://hub:7700\"\ntoken_file = \"~/.config/saarthi/client-token\"\n").unwrap();
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());

        // directly: `hub`
        let (route, token) = Config::load(&path).unwrap().resolve(None, None, true, &path).unwrap();
        assert!(matches!(route.via, Via::Direct));
        assert_eq!(route.address, "http://hub:7700");
        assert_eq!(token, home.join(".config/saarthi/client-token"));

        // by default through the tailnet: the hub's own name there, and the node's key
        let (route, _) = Config::load(&path).unwrap().resolve(None, None, false, &path).unwrap();
        assert_eq!(route.address, TAILNET_HUB);
        assert!(matches!(&route.via, Via::Agent(Some(k)) if *k == home.join(".config/saarthi/tailnet-authkey")));

        // `tailnet_hub` and `tailnet_authkey_file` when set, and `--hub` over either
        std::fs::write(&path, "hub = \"http://hub:7700\"\ntoken_file = \"/t\"\ntailnet_hub = \"http://hub.ts:7700\"\ntailnet_authkey_file = \"~/k\"\n").unwrap();
        let (route, _) = Config::load(&path).unwrap().resolve(None, None, false, &path).unwrap();
        assert_eq!(route.address, "http://hub.ts:7700");
        assert!(matches!(&route.via, Via::Agent(Some(k)) if *k == home.join("k")));
        // `direct = true` in the file, as `--direct`
        std::fs::write(&path, "hub = \"http://hub:7700\"\ntoken_file = \"/t\"\ndirect = true\n").unwrap();
        let (route, _) = Config::load(&path).unwrap().resolve(None, None, false, &path).unwrap();
        assert!(matches!(route.via, Via::Direct));
        let (route, token) = Config::load(&path)
            .unwrap()
            .resolve(Some("http://other:7700".into()), Some("/tmp/t".into()), true, &path)
            .unwrap();
        assert_eq!((route.address.as_str(), token), ("http://other:7700", PathBuf::from("/tmp/t")));
    }

    #[test]
    fn no_config_and_no_flags_names_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ctl.toml");
        assert_eq!(Config::load(&path).unwrap(), Config::default());
        let err = Config::default().resolve(None, Some("/t".into()), true, &path).unwrap_err().to_string();
        assert!(err.contains("--hub") && err.contains("ctl.toml"), "{err}");
        std::fs::write(&path, "hubb = \"x\"\n").unwrap();
        assert!(Config::load(&path).is_err());
    }
}
