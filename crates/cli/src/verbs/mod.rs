//! The verbs: `saarthi start`, `send`, `wait`, `show`, `ls`, … Each is a call of control v2 by `saarthi-client`, for a person
//! at a terminal and, with `--json`, for a script (ADR-0103). `saarthi ctl` stays beside them as it was.

mod args;
pub mod forms;
mod mcp;
mod run;
mod trust;

pub use args::Verb;
use std::io::{ErrorKind, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use saarthi_client::Failure;
use serde::Serialize;

use crate::plain::plain;

/// The exit codes, which the guide lists.
pub mod code {
    pub const DONE: i32 = 0;
    pub const CANNOT: i32 = 1;
    pub const TIME_OVER: i32 = 2;
    pub const REFUSED: i32 = 3;
    pub const NOT_THERE: i32 = 4;
    pub const BROKEN_OFF: i32 = 5;
    pub const UNSURE: i32 = 6;
    pub const FOR_A_PERSON: i32 = 7;
    /// As sysexits.h has it, since 2, which clap gives, is the time's.
    pub const USAGE: i32 = 64;
}

/// Why a verb did not do what it was asked, as it is printed.
pub struct Broken {
    why: Box<forms::Why>,
    code: i32,
}

type Did = Result<i32, Broken>;

impl From<Failure> for Broken {
    fn from(f: Failure) -> Self {
        let code = match f {
            Failure::Refused { .. } | Failure::Unauthenticated { .. } | Failure::Spent { .. } => code::REFUSED,
            Failure::Away { .. } | Failure::Unreached { .. } | Failure::Again { .. } => code::NOT_THERE,
            Failure::Unsure { .. } => code::UNSURE,
            _ => code::CANNOT,
        };
        Self { why: Box::new((&f).into()), code }
    }
}

impl Broken {
    fn new(kind: &str, message: impl Into<String>, code: i32) -> Self {
        let why = forms::Why { kind: kind.into(), message: message.into(), ..Default::default() };
        Self { why: why.into(), code }
    }

    /// What was typed, or what is read beside it, makes no sense.
    fn usage(message: impl Into<String>) -> Self {
        Self::new("invalid", message, code::USAGE)
    }

    /// It came to it with this session, which is there.
    fn of(mut self, session: &saarthi_client::Session) -> Self {
        self.why.session = Some(session.id().into());
        self.why.cursor = forms::cursor(session.place());
        self
    }
}

/// Whoever read what is printed has gone, as `head` does.
static GONE: AtomicBool = AtomicBool::new(false);

/// Where a verb says what came of it.
#[derive(Clone, Copy)]
struct Out {
    json: bool,
}

impl Out {
    /// The object, or for a person the line; nothing when that is empty.
    fn say(self, form: &impl Serialize, line: impl FnOnce() -> String) {
        let text = match self.json {
            true => forms::json(form),
            false => plain(&line()).into_owned(),
        };
        if text.is_empty() || self.unread() {
            return;
        }
        match writeln!(std::io::stdout(), "{text}") {
            Ok(()) => {}
            // What was asked is done all the same, or not, and the code says it.
            Err(e) if e.kind() == ErrorKind::BrokenPipe => GONE.store(true, Ordering::Relaxed),
            Err(e) => {
                self.beside(&format!("saarthi: what came of it could not be written: {e}"));
                std::process::exit(code::CANNOT)
            }
        }
    }

    /// Whether nobody reads it any more: what would go on for good ends.
    fn unread(self) -> bool {
        GONE.load(Ordering::Relaxed)
    }

    /// Until nobody reads it any more, looked for each second: a reader may go after the last thing there was to say, and the
    /// next may be hours away.
    async fn until_unread(self) {
        // An error or a hang-up is told whatever is asked for, but a Mac tells it only to who asks for something, here what never
        // comes at the end that is written to. A file or a terminal has neither.
        let closed = || {
            let mut fd = libc::pollfd { fd: libc::STDOUT_FILENO, events: libc::POLLRDBAND, revents: 0 };
            // SAFETY: one descriptor, which lives as long as the call.
            unsafe { libc::poll(&mut fd, 1, 0) > 0 && fd.revents & (libc::POLLERR | libc::POLLHUP) != 0 }
        };
        while !self.unread() && !closed() {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    /// Beside it, for a person who looks on.
    fn beside(self, words: &str) {
        if !words.is_empty() {
            let _ = writeln!(std::io::stderr(), "{}", plain(words));
        }
    }
}

/// Does it, and gives the program's exit code.
pub async fn run(verb: Verb) -> i32 {
    let json = verb.json();
    match verb.go().await {
        Ok(code) => code,
        Err(Broken { why, code }) => {
            failed(json, *why);
            code
        }
    }
}

fn failed(json: bool, why: forms::Why) {
    let out = Out { json };
    // Some of what the hub says to a person at the harness begins so already.
    out.beside(&format!("saarthi: {}", why.message.trim_start_matches("saarthi: ")));
    if json {
        out.say(&forms::Failed { error: why }, String::new);
    }
}

/// A command line that could not be read, when it was a verb's: `ctl` and the others end with clap's own code.
pub fn misread(e: clap::Error) -> ! {
    use clap::error::ErrorKind::*;
    let mut words = std::env::args().skip(1);
    let others = ["tui", "ctl", "run", "connect", "cp", "agent", "why", "join", "invite"];
    let other = words.next().is_none_or(|w| others.contains(&&*w));
    if other || matches!(e.kind(), DisplayHelp | DisplayVersion | DisplayHelpOnMissingArgumentOrSubcommand) {
        e.exit();
    }
    let _ = e.print();
    if words.any(|w| w == "--json") {
        let why = forms::Why { kind: "invalid".into(), message: e.to_string(), ..Default::default() };
        Out { json: true }.say(&forms::Failed { error: why }, String::new);
    }
    std::process::exit(code::USAGE)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    /// The calls of control v2, each by its verb; or why it has none.
    const CALLS: &[(&str, &str)] = &[
        ("Hub.Hello", "whoami"),
        ("Hub.Invited", "join"),
        ("Hub.Redeem", "join"),
        ("Sessions.Start", "start"),
        ("Sessions.Resume", "resume"),
        ("Sessions.Send", "send"),
        ("Sessions.Unqueue", "unqueue"),
        ("Sessions.Interrupt", "interrupt"),
        ("Sessions.Kill", "kill"),
        ("Sessions.SetModel", "set"),
        ("Sessions.SetMode", "set"),
        ("Sessions.SetAccount", "set"),
        ("Sessions.TaskOutput", "tasks"),
        ("Sessions.Tasks", "tasks"),
        ("Sessions.StopTask", "tasks"),
        ("Sessions.Commands", "none: it is for the menu that opens as somebody types a slash"),
        ("Sessions.Get", "about"),
        ("Sessions.List", "ls"),
        ("Sessions.Events", "show"),
        ("Sessions.Wait", "wait"),
        ("Sessions.SetLabels", "label"),
        ("Sessions.Delete", "rm"),
        ("Sessions.GetDraft", "draft"),
        ("Sessions.SetDraft", "draft"),
        ("Sessions.Ask", "ask"),
        ("Sessions.Count", "none: it is for the numbers beside a filter, and `ls` has the sessions"),
        ("Requests.List", "ls"),
        ("Requests.Resolve", "allow"),
        ("Watch.Watch", "watch"),
        ("Nodes.List", "ls"),
        ("Nodes.Health", "node"),
        ("Nodes.Set", "node"),
        ("Nodes.LookAtFolder", "trust"),
        ("Nodes.TrustFolder", "trust"),
        ("Nodes.Shells", "node"),
        ("Nodes.KillShell", "none: a shell is ended where it is open"),
        ("Nodes.Terminal", "connect"),
        ("Nodes.Exec", "connect"),
        ("Nodes.Service", "none: `ctl service` has it"),
        ("Accounts.List", "accounts"),
        ("Accounts.Models", "models"),
        ("Accounts.Set", "none: `ctl account-expiry` and `ctl account-model` have it"),
        ("Accounts.Share", "none: `ctl share` has it"),
        ("Quotas.List", "quotas"),
        ("Quotas.Set", "none: `ctl set-quota` has it"),
        ("Quotas.Remove", "none: `ctl remove-quota` has it"),
        ("Stats.Query", "stats"),
        ("Labels.Values", "labels"),
        ("Labels.Rules", "rules"),
        ("Labels.SetRule", "rule"),
        ("Labels.DeleteRule", "rule"),
        ("Notifications.Subscribe", "none: a phone's"),
        ("Notifications.RegisterPush", "none: a phone's"),
        ("Admin.Invite", "invite"),
        ("Admin.", "none: the admin page has them, and `ctl` some, until `saarthi admin` does"),
    ];

    #[test]
    fn every_call_has_a_verb_or_a_reason_why_not() {
        let mut calls = Vec::new();
        for file in std::fs::read_dir("../proto/proto/saarthi/control/v2").unwrap() {
            let mut service = String::new();
            for line in std::fs::read_to_string(file.unwrap().path()).unwrap().lines() {
                if let Some(s) = line.strip_prefix("service ") {
                    service = s.trim_end_matches(" {").into();
                } else if let Some(c) = line.trim_start().strip_prefix("rpc ") {
                    calls.push(format!("{service}.{}", c.split_once('(').unwrap().0));
                }
            }
        }
        assert!(calls.len() > 50);
        let of = |call: &str| CALLS.iter().find(|(c, _)| *c == call || c.ends_with('.') && call.starts_with(c));
        let verbs: Vec<String> = crate::Cli::command().get_subcommands().map(|c| c.get_name().into()).collect();
        for call in &calls {
            let (_, verb) = of(call).unwrap_or_else(|| panic!("{call} has no verb"));
            assert!(verb.starts_with("none: ") || verbs.contains(&verb.to_string()), "{call}: {verb}");
        }
        let gone = CALLS.iter().find(|(c, _)| !c.ends_with('.') && !calls.contains(&c.to_string()));
        assert_eq!(gone, None);
        crate::Cli::command().debug_assert();
    }
}
