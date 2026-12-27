//! What `saarthi ctl` takes.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Subcommand;
use saarthi_proto::control::v2::quota;

#[derive(Subcommand)]
pub enum Admin {
    /// Print a one-time link that registers a passkey for a person on the admin page:
    /// single-use, for 24 hours. Open it in the browser that should hold the passkey.
    Enrol { person: String },
    /// Let a person use the hub (ADR-0082), and print the link for their first passkey. One who left is back.
    Onboard {
        person: String,
        /// `member`, `monitor` or `admin`.
        #[arg(long, default_value = "member")]
        role: String,
    },
    /// End all that a person has here: passkeys, clients, machines, apps and accounts. Their sessions stay in history.
    Offboard {
        person: String,
        /// As it ends what they have open at once.
        #[arg(long, required = true)]
        yes: bool,
    },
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
        account: AccountChoice,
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
        account: AccountChoice,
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
        account: AccountChoice,
    },
    /// Label a session, any session, live or ended (ADR-0088): `key=value` to set, `--remove
    /// key` to take one off, which no rule gives it again; prints its labels after.
    Label {
        node: String,
        session_id: String,
        #[arg(value_parser = label)]
        set: Vec<(String, String)>,
        #[arg(long)]
        remove: Vec<String>,
    },
    /// The rules that label everybody's sessions under a directory (ADR-0088). `saarthi rules` has the others too.
    LabelRules,
    /// Set a rule: every session in `dir` or under it gets these labels, unless somebody
    /// set the key; the sessions the hub holds there now too. An admin's. `saarthi rule` has more to go by.
    LabelRule {
        id: String,
        dir: String,
        #[arg(value_parser = label, required = true)]
        labels: Vec<(String, String)>,
    },
    /// Remove a rule, and with it the labels that it gave.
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
    /// The accounts the hub has (ADR-0039): when each one's token expires, and its latest usage.
    #[command(alias = "tokens")]
    Accounts,
    /// Set when an account's token expires by hand (`YYYY-MM-DD`), or `clear` it back to a year
    /// after the hub first saw the token.
    #[command(alias = "token-expiry")]
    AccountExpiry { name: String, date: String },
    /// Set the model a session under an account starts on when none is picked
    /// (ADR-0079): an alias such as `opus` or a model id, or `clear` for Claude Code's own.
    #[command(alias = "token-model")]
    AccountModel { name: String, model: String },
    /// Let another person's sessions run under an account (ADR-0113), or with `--end` no more, from their next request on, and
    /// their limit on it is removed. Its owner's, and an admin's.
    Share {
        account: String,
        person: String,
        #[arg(long)]
        end: bool,
    },
    /// The quotas on the hub's accounts (ADR-0111): whose, how much of what, and how much of it is used.
    Quotas,
    /// Give a person, a project, a label, a client, or the sessions without a label so much of an account and no more. An
    /// admin's, and the account's owner's.
    SetQuota {
        account: String,
        #[command(flatten)]
        whom: Whom,
        #[command(flatten)]
        much: Much,
        /// The time zone in which a day begins, as `Asia/Kolkata`; this machine's when omitted.
        #[arg(long)]
        zone: Option<String>,
        /// Refuse nothing, and only say when it is nearly or wholly used up.
        #[arg(long)]
        only_warn: bool,
        /// Change this one, as `quotas` names it, in place of making another.
        #[arg(long, default_value = "")]
        id: String,
    },
    /// Remove a quota: what it held up goes on.
    RemoveQuota { id: String },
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
    /// Set the account a node's spawned sessions run under when none is picked.
    #[command(alias = "default-token")]
    DefaultAccount {
        node: String,
        #[arg(required_unless_present = "own_login")]
        name: Option<String>,
        /// The node's own login instead of one of the hub's.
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
        #[arg(value_parser = saarthi_core::vocabulary::MODES.map(|m| m.value))]
        mode: String,
    },
    /// Move a session to another of the hub's accounts (ADR-0086): a running one from its
    /// next API request, with no restart; an ended one from its next resume. Only a session
    /// under one of the hub's accounts can move while it runs.
    SwitchAccount { node: String, session_id: String, account: String },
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

/// Which account a spawn or resume runs under (ADR-0039).
#[derive(Debug, clap::Args)]
pub struct AccountChoice {
    /// One of the hub's accounts (`saarthi ctl accounts`). Without it a spawn runs under the node's default
    /// and a resume under the session's last.
    #[arg(long, alias = "claude-token")]
    account: Option<String>,
    /// The node's own login, not one of the hub's.
    #[arg(long, conflicts_with = "account")]
    own_login: bool,
}

impl AccountChoice {
    pub(super) fn pick(self) -> Option<String> {
        if self.own_login { Some(String::new()) } else { self.account }
    }
}

/// Whose sessions a quota counts.
#[derive(Debug, clap::Args)]
#[group(required = true, multiple = false)]
pub struct Whom {
    /// Those of a project, which is the label `project`.
    #[arg(long)]
    project: Option<String>,
    /// Those with this label, `key=value`.
    #[arg(long, value_parser = label)]
    label: Option<(String, String)>,
    /// Those that have no label of this key: `project`.
    #[arg(long, value_name = "KEY")]
    without: Option<String>,
    /// Those that this client started.
    #[arg(long)]
    client: Option<String>,
    /// Those that are for this person, whatever of theirs started each.
    #[arg(long)]
    person: Option<String>,
}

impl Whom {
    pub(super) fn pick(self) -> quota::Whom {
        let label = |key: String, value| quota::Whom::Label(quota::OfLabel { key, value });
        match self {
            Self { project: Some(p), .. } => label("project".into(), Some(p)),
            Self { label: Some((key, value)), .. } => label(key, Some(value)),
            Self { without: Some(key), .. } => label(key, None),
            Self { person: Some(name), .. } => quota::Whom::Person(name),
            Self { client, .. } => quota::Whom::Client(client.unwrap_or_default()),
        }
    }
}

/// How much it is of, and over what.
#[derive(Debug, clap::Args)]
pub struct Much {
    /// So many percent of the account's own window, 1 to 100: of its week, or with `--per five-hours` of those.
    #[arg(long, conflicts_with = "tokens", required_unless_present = "tokens")]
    percent: Option<f64>,
    /// So many tokens that did not come from the cache: `500k`, `2m`.
    #[arg(long, value_parser = many)]
    tokens: Option<f64>,
    /// `day`, `week` or `month` for tokens; `week` or `five-hours` for percent.
    #[arg(long, default_value = "week", value_parser = ["day", "week", "month", "five-hours"])]
    per: String,
}

impl Much {
    /// How much, and over what.
    pub(super) fn pick(self) -> Result<(f64, quota::Period)> {
        use quota::Period::*;
        Ok(match (self.percent, self.tokens, self.per.as_str()) {
            (Some(p), _, "week") => (p, SevenDays),
            (Some(p), _, "five-hours") => (p, FiveHours),
            (Some(_), ..) => anyhow::bail!("an account's window is a week or five hours: --per week, --per five-hours"),
            (_, Some(n), "day") => (n, Day),
            (_, Some(n), "week") => (n, Week),
            (_, Some(n), "month") => (n, Month),
            _ => anyhow::bail!("tokens are counted --per day, week or month"),
        })
    }
}

/// `500k`, `2.5m`, `1000`.
fn many(s: &str) -> Result<f64, String> {
    let s = s.to_ascii_lowercase();
    let (n, times) = match (s.strip_suffix('k'), s.strip_suffix('m')) {
        (Some(n), _) => (n, 1e3),
        (_, Some(n)) => (n, 1e6),
        _ => (s.as_str(), 1.0),
    };
    n.parse::<f64>().map(|n| n * times).map_err(|_| format!("{s:?} is no number of tokens: 500k, 2m"))
}

/// A `key=value` label.
pub fn label(s: &str) -> Result<(String, String), String> {
    let (k, v) = s.split_once('=').ok_or("a label is key=value")?;
    Ok((k.to_string(), v.to_string()))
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
