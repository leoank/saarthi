//! What each verb does.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

use saarthi_client::facts::{ToolStatus, fact::Body};
use saarthi_client::{Change, Failure, Hub, On, Session, Waited, new_id, question, v2};
use saarthi_core::Unanswered;
use saarthi_core::format::{ago, amount, date, span};
use saarthi_core::quotas::unanswered_says;
use saarthi_node::outbox::now_ms;
use tonic::transport::Uri;

use super::args::{self, To, Until, Verb, Waits, What, With, said};
use super::forms::{self, cursor, done, place};
use super::{Broken, Did, Out, code, mcp};
use crate::plain::name;

/// The hub that the flags name, else `ctl.toml`, else the one that this machine joined.
pub(super) async fn hub(args: crate::HubArgs) -> Result<Hub, Broken> {
    let (route, token) =
        crate::to_the_hub(args.hub, args.token_file, args.direct).map_err(|e| Broken::usage(format!("{e:#}")))?;
    let whole = |u: &Uri| matches!(u.scheme_str(), Some("http" | "https")) && u.host().is_some_and(|h| !h.is_empty());
    // By this machine's node there is no address to go by, and it may be told in words.
    let by_node = matches!(route.via, crate::route::Via::Socket(_));
    if !by_node && !route.address.trim().parse::<Uri>().is_ok_and(|u| whole(&u)) {
        return Err(Broken::usage(format!("{:?} is no address of a hub: write http://<host>:<port>", route.address)));
    }
    let channel = route.channel().await;
    let channel = channel.map_err(|e| Broken::from(Failure::Unreached { message: format!("{e:#}") }))?;
    Ok(Hub::over(channel, token))
}

/// How the hub is reached that the flags name, or else is found.
fn way(args: crate::HubArgs) -> Result<crate::route::Route, Broken> {
    let found = crate::to_the_hub(args.hub, args.token_file, args.direct);
    found.map(|(route, _)| route).map_err(|e| Broken::usage(format!("{e:#}")))
}

/// How the launcher begins that a session is to the hub.
pub(super) const SESSIONS: &str = "session:";

/// What a person is told when a machine answers for itself.
const AWAY: &str = "hub away: this machine only";

/// And when the hub is there, and the machine's credential is over: in the hub's words.
fn away(hello: &v2::HelloResponse) -> String {
    match hello.hub_refuses {
        true => format!("the hub knows this machine no more: this machine only. {}", hello.hub_said),
        false => AWAY.into(),
    }
}

fn text(given: String) -> Result<String, Broken> {
    match given.as_str() {
        "-" => std::io::read_to_string(std::io::stdin()).map_err(|e| Broken::usage(format!("reading stdin: {e}"))),
        _ => Ok(given),
    }
}

/// The names of the nodes by their ids.
pub(super) async fn names(hub: &Hub) -> Result<HashMap<String, String>, Failure> {
    Ok(hub.nodes().await?.into_iter().map(|n| (n.id, n.name)).collect())
}

/// A prompt, if there is one to send; and whether there is a turn to wait for.
fn prompted(given: Option<String>, waits: &Waits) -> Result<Option<String>, Broken> {
    let prompt = given.map(text).transpose()?;
    if prompt.as_ref().is_some_and(|p| p.trim().is_empty()) {
        return Err(Broken::usage("the prompt is empty: leave it out for a session that waits for one"));
    }
    if prompt.is_none() && waits.any() {
        return Err(Broken::usage("there is no prompt, and so no turn to wait for"));
    }
    Ok(prompt)
}

/// A directory as the sessions in it know it: from the top, and by no link of this machine's.
fn dir(given: String, out: Out) -> String {
    let real = std::fs::canonicalize(&given).map_or(given.clone(), |p| p.to_string_lossy().into_owned());
    if real != given {
        out.beside(&format!("{given} is {real} here"));
    }
    real
}

fn filter(of: args::Of, out: Out) -> v2::Filter {
    v2::Filter {
        node: of.node.unwrap_or_default(),
        cwd: said(of.dir).map(|d| dir(d, out)).unwrap_or_default(),
        launched_by: of.by.unwrap_or_default(),
        person: of.person.unwrap_or_default(),
        labels: of.labels.into_iter().collect(),
        ..Default::default()
    }
}

/// So long ago, as `stats` and `ctl` read it.
fn since(s: &str) -> Result<i64, Broken> {
    // Minutes too, for what is measured every few seconds.
    if let Some(n) = s.strip_suffix('m').and_then(|n| n.parse::<i64>().ok()) {
        return Ok(now_ms() - n * 60_000);
    }
    crate::ctl::since_ms(s, now_ms()).map_err(|e| Broken::usage(e.to_string()))
}

macro_rules! json {
    ($self:ident: $($V:ident)*) => { match $self { $(Self::$V(w) => w.to.json,)* Self::Mcp(_) => false } };
}

impl Verb {
    pub fn json(&self) -> bool {
        json!(self: Start Send Wait Resume Fork Show About Interrupt Kill Rm Set Label Unqueue Tasks Draft Ask Allow Deny
            Answer Ls Watch Stats Whoami Accounts Models Quotas Labels Rules Rule Node Trust)
    }

    pub async fn go(self) -> Did {
        async fn at(to: To) -> Result<(Hub, Out), Broken> {
            Ok((hub(to.hub).await?, Out { json: to.json }))
        }
        match self {
            Self::Start(With { args, to }) => {
                let prompt = prompted(args.prompt, &args.how.waits)?;
                let (hub, out) = at(to).await?;
                let mut start = hub.start(On::node(args.node).dir(args.dir));
                if let Some(h) = said(args.harness) {
                    start = start.harness(h);
                }
                let (start, waits) = how(start, prompt, args.how);
                begun(out, start.await?, waits).await
            }
            Self::Fork(With { args, to }) => {
                let prompt = prompted(args.prompt, &args.how.waits)?;
                let (hub, out) = at(to).await?;
                let (mut start, waits) = how(hub.session(args.session).fork(), prompt, args.how);
                if let [node, dir] = &args.to[..] {
                    start = start.on(On::node(node).dir(dir));
                }
                if let Some(item) = args.at {
                    start = start.at(item);
                }
                if args.skip_memory {
                    start = start.skip_memory();
                }
                begun(out, start.await?, waits).await
            }
            Self::Resume(With { args, to }) => {
                let prompt = prompted(args.prompt, &args.waits)?;
                let (hub, out) = at(to).await?;
                let mut s = hub.session(args.session);
                let mut resume = s.resume().prompt(prompt.unwrap_or_default());
                if let Some(id) = args.request_id {
                    resume = resume.request_id(id);
                }
                if let Some(a) = args.account.pick() {
                    resume = resume.account(a);
                }
                if let Some(m) = said(args.model) {
                    resume = resume.model(m);
                }
                resume.await?;
                begun(out, s, args.waits).await
            }
            Self::Send(With { args, to }) => {
                let prompt = text(args.prompt)?;
                if prompt.trim().is_empty() && args.attach.is_empty() {
                    return Err(Broken::usage("the prompt is empty"));
                }
                let mut pictures = Vec::new();
                for file in &args.attach {
                    let data = std::fs::read(file).map_err(|e| Broken::usage(format!("{}: {e}", file.display())))?;
                    pictures.push((file.file_name().unwrap_or_default().to_string_lossy().into_owned(), data));
                }
                let (hub, out) = at(to).await?;
                let mut s = hub.session(args.session);
                let mut send = s.send(prompt);
                if args.queue {
                    send = send.queued();
                }
                if args.interrupt {
                    send = send.after_interrupt();
                }
                if let Some(id) = args.request_id {
                    send = send.request_id(id);
                }
                for (name, data) in pictures {
                    send = send.attach(name, data);
                }
                let sent = send.await?;
                out.beside(&sent.note);
                if args.waits.any() {
                    return waits(out, &mut s, args.waits).await;
                }
                let form = forms::Sent {
                    session: s.id().into(),
                    queued: sent.queued,
                    note: forms::some(&sent.note),
                    cursor: cursor(s.place()),
                };
                out.say(&form, || form.queued.as_ref().map_or("sent".into(), |id| format!("queued {id}")));
                Ok(code::DONE)
            }
            Self::Wait(With { args, to }) => {
                let after = args.after.as_deref().map(place).transpose()?;
                let (hub, out) = at(to).await?;
                let mut s = hub.session(args.session);
                if let Some(after) = after {
                    s = s.after(after);
                }
                waits(out, &mut s, Waits { wait: true, until: Some(args.until), timeout: args.timeout }).await
            }
            Self::Show(With { args, to }) => {
                let after = args.after.as_deref().map(place).transpose()?;
                let (hub, out) = at(to).await?;
                show(out, &hub.session(&args.session), args, after).await
            }
            Self::About(With { args, to }) => {
                let (hub, out) = at(to).await?;
                let ask = v2::GetRequest { session: args.session };
                let got = hub.ask(ask, |c, r| async move { c.sessions().get(r).await }).await?;
                let names = names(&hub).await?;
                let node = got.session.as_ref().and_then(|s| names.get(&s.node)).cloned();
                let form = forms::about(got, node.as_deref());
                out.say(&form, || about_text(&form));
                Ok(code::DONE)
            }
            Self::Interrupt(With { args, to }) => {
                let (hub, out) = at(to).await?;
                hub.session(args.session).interrupt().await?;
                over(out, "")
            }
            Self::Kill(With { args, to }) => {
                let (hub, out) = at(to).await?;
                let ask = v2::KillRequest { session: args.session };
                let r = hub.ask(ask, |c, r| async move { c.sessions().kill(r).await }).await?;
                over(out, if r.was_over { "it had ended" } else { "" })
            }
            Self::Trust(With { args, to }) => {
                let (hub, out) = at(to).await?;
                super::trust::trust(out, &hub, args).await
            }
            Self::Rm(With { args, to }) => {
                if !args.yes {
                    sure(&args.session)?;
                }
                let (hub, out) = at(to).await?;
                let ask = v2::DeleteRequest { session: args.session };
                hub.act(ask, |c, r| async move { c.sessions().delete(r).await }).await?;
                over(out, "")
            }
            Self::Set(With { args, to }) => {
                let mode = said(args.mode).map(|m| if m == "manual" { "default".into() } else { m });
                let change = args::Set { mode, model: said(args.model), effort: said(args.effort), ..args };
                if change.mode.is_none()
                    && change.model.is_none()
                    && change.effort.is_none()
                    && !change.account.is_said()
                {
                    return Err(Broken::usage("say what to change: what was given is empty"));
                }
                let (hub, out) = at(to).await?;
                set(out, &hub, change).await
            }
            Self::Label(With { args, to }) => {
                let (set, sessions): (Vec<_>, Vec<_>) = args.what.into_iter().partition(|w| w.contains('='));
                if sessions.is_empty() || set.is_empty() && args.remove.is_empty() {
                    return Err(Broken::usage("name a session, and a label to set (key=value) or to --remove"));
                }
                let set = set.iter().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
                let (hub, out) = at(to).await?;
                let ask = v2::SetLabelsRequest { sessions, set, remove: args.remove };
                for l in hub.ask(ask, |c, r| async move { c.sessions().set_labels(r).await }).await?.sessions {
                    let form = forms::labelled(l);
                    out.say(&form, || format!("{}  {}", form.session, labels(&form.labels, &form.labels_by)));
                }
                Ok(code::DONE)
            }
            Self::Unqueue(With { args, to }) => {
                let (hub, out) = at(to).await?;
                let ask = v2::UnqueueRequest { session: args.session, queued: args.id, send: args.send };
                let r = hub.ask(ask, |c, r| async move { c.sessions().unqueue(r).await }).await?;
                over(out, if r.was_gone { "it waited there no more" } else { "" })
            }
            Self::Tasks(With { args, to }) => {
                let (hub, out) = at(to).await?;
                tasks(out, &hub, args).await
            }
            Self::Draft(With { args, to }) => {
                let typed = if args.clear { Some(String::new()) } else { args.text.map(text).transpose()? };
                let (hub, out) = at(to).await?;
                let session = args.session;
                let d = match typed {
                    Some(text) => {
                        let ask = v2::SetDraftRequest { session, text };
                        hub.ask(ask, |c, r| async move { c.sessions().set_draft(r).await }).await?
                    }
                    None => {
                        let ask = v2::GetDraftRequest { session };
                        hub.ask(ask, |c, r| async move { c.sessions().get_draft(r).await }).await?
                    }
                };
                out.say(&forms::Draft::from(d.clone()), || d.text);
                Ok(code::DONE)
            }
            Self::Ask(With { args, to }) => {
                let (hub, out) = at(to).await?;
                let (id, session) = (args.request_id.unwrap_or_else(new_id), args.session);
                let ask = hub.session(&session).ask([question(args.question, args.options)]).request_id(&id);
                let asked = ask.await?;
                let away = Cell::new(None);
                let answered = async {
                    tokio::select! {
                        got = asked.answered() => got,
                        never = tells(out, hub.session(&session), false, &away) => never,
                    }
                };
                let Some(got) = within(args.timeout, answered).await else {
                    let mut e = time_over(&away, "nobody has answered yet".into());
                    e.why.request_id = Some(id);
                    return Err(e);
                };
                let form = forms::Answers { request: Some(asked.id().into()), answers: got?.into_iter().collect() };
                out.say(&form, || form.answers.values().flatten().cloned().collect::<Vec<_>>().join("\n"));
                Ok(code::DONE)
            }
            Self::Allow(With { args, to }) => {
                let (hub, out) = at(to).await?;
                hub.allow(&args.request).await?;
                over(out, "")
            }
            Self::Deny(With { args, to }) => {
                let (hub, out) = at(to).await?;
                hub.deny(&args.request, &args.message).await?;
                over(out, "")
            }
            Self::Answer(With { args, to }) => {
                let (hub, out) = at(to).await?;
                answer(&hub, args).await?;
                over(out, "")
            }
            Self::Ls(With { args, to }) => {
                applies(&args)?;
                let by = way(to.hub.clone())?;
                let (hub, out) = at(to).await?;
                // Not a line of the list, and nothing that a script reads.
                if by.way() == "machine" {
                    let hello = hub.hello().await?;
                    if hello.hub_away {
                        eprintln!("{}", away(&hello));
                    }
                }
                knows_whose(&hub, &args.of).await?;
                ls(out, &hub, args).await
            }
            Self::Watch(With { args, to }) => {
                let (hub, out) = at(to).await?;
                knows_whose(&hub, &args).await?;
                watch(out, &hub, filter(args, out)).await
            }
            Self::Stats(With { args, to }) => {
                let since_ms = since(&args.since)?;
                let (group_by, label) = group(&args.group)?;
                let (hub, out) = at(to).await?;
                knows_whose(&hub, &args.of).await?;
                let filter = Some(filter(args.of, out));
                let ask = v2::StatsRequest { filter, since_ms, group_by: group_by.into(), label, ..Default::default() };
                let r = hub.ask(ask, |c, r| async move { c.stats().query(r).await }).await?;
                let head = format!(
                    "by {}, since {}\n{:<28} {:>5} {:>6} {:>9} {:>7}",
                    args.group, args.since, "", "sess", "turns", "active", "output"
                );
                if !out.json {
                    out.say(&(), || head);
                }
                let all = r.groups.into_iter().map(|g| (g, false)).chain(r.total.map(|g| (g, true)));
                for (g, total) in all {
                    let form = forms::group(g, total);
                    out.say(&form, || group_line(&form));
                }
                Ok(code::DONE)
            }
            Self::Whoami(With { to, .. }) => {
                let route = way(to.hub.clone())?;
                let (hub, out) = at(to).await?;
                let r = hub.hello().await?;
                let you = r.you.clone().unwrap_or_default();
                let of_a_session = you.launcher.starts_with(SESSIONS);
                let form = forms::Whoami {
                    launcher: forms::some(&you.launcher),
                    person: forms::some(&you.person),
                    node_id: forms::some(&you.node),
                    tailnet: forms::some(&you.tailnet),
                    hub: forms::some(&r.version).filter(|_| !r.hub_away),
                    revision: r.revision,
                    saarthi: env!("CARGO_PKG_VERSION").into(),
                    way: if of_a_session { "session" } else { route.way() }.into(),
                    hub_away: r.hub_away,
                    hub_refuses: r.hub_refuses,
                };
                out.say(&form, || {
                    if form.hub_away {
                        let who = format!("{}, for {}", you.launcher, you.person);
                        return format!("{who}\n{}, saarthi {}", away(&r), form.saarthi);
                    }
                    let way = match form.way.as_str() {
                        "machine" => "by this machine's node".into(),
                        "session" => "by this session's own socket".into(),
                        "tailnet" => format!("at {}, over its tailnet", route.address),
                        _ => format!("at {}", route.address),
                    };
                    format!("{}, for {}\nhub {} {way}, saarthi {}", you.launcher, you.person, r.version, form.saarthi)
                });
                Ok(code::DONE)
            }
            Self::Accounts(With { to, .. }) => {
                let (hub, out) = at(to).await?;
                let r = hub.ask(v2::ListAccountsRequest {}, |c, r| async move { c.accounts().list(r).await }).await?;
                if r.accounts.is_empty() {
                    out.beside("the hub has no account for you: your sessions run on each machine's own login, `--account local`");
                }
                for a in r.accounts {
                    let form = forms::Account::from(a);
                    out.say(&form, || account_line(&form));
                }
                Ok(code::DONE)
            }
            Self::Models(With { args, to }) => {
                let (hub, out) = at(to).await?;
                let account = if args.own_login { "local".into() } else { args.account };
                let ask = v2::ModelsRequest {
                    account,
                    node: args.node.unwrap_or_default(),
                    harness: args.harness.unwrap_or_default(),
                    session: args.session.unwrap_or_default(),
                };
                let got = hub.models(ask).await?;
                if !got.unlisted.is_empty() {
                    out.beside(&format!("{}: name one after --model as the agent has it", got.unlisted));
                }
                if !got.usual.is_empty() {
                    out.beside(&format!("without --model: {}", got.usual));
                }
                for m in got.models {
                    let form = forms::Model::from(m);
                    out.say(&form, || format!("{}  {}", form.id, form.name.as_deref().unwrap_or_default()));
                }
                Ok(code::DONE)
            }
            Self::Quotas(With { to, .. }) => {
                let (hub, out) = at(to).await?;
                let r = hub.ask(v2::ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await?;
                for q in r.quotas {
                    let line = crate::ctl::quota_line(&q);
                    out.say(&forms::Quota::from(q), || line);
                }
                for u in r.unread {
                    out.beside(&format!(
                        "{}: {} answers of the last 32 days could not be counted",
                        u.account, u.answers
                    ));
                }
                Ok(code::DONE)
            }
            Self::Labels(With { args, to }) => {
                let (hub, out) = at(to).await?;
                let ask = v2::ValuesRequest { label: args.key };
                for v in hub.ask(ask, |c, r| async move { c.labels().values(r).await }).await?.values {
                    let form = forms::Value::from(v);
                    out.say(&form, || format!("{}  {} sessions", name(&form.value), form.sessions));
                }
                Ok(code::DONE)
            }
            Self::Rules(With { to, .. }) => {
                let (hub, out) = at(to).await?;
                for r in hub.ask(v2::RulesRequest {}, |c, r| async move { c.labels().rules(r).await }).await?.rules {
                    let form = forms::Rule::from(r);
                    out.say(&form, || rule_line(&form));
                }
                Ok(code::DONE)
            }
            Self::Rule(With { args, to }) => {
                let (hub, out) = at(to).await?;
                let (id, dry_run) = (args.id.clone(), args.dry_run);
                let form = if args.remove {
                    let ask = v2::DeleteRuleRequest { id: args.id };
                    let r = hub.ask(ask, |c, r| async move { c.labels().delete_rule(r).await }).await?;
                    forms::Filed { rule: id, gain: None, lose: r.cleared, dry_run }
                } else {
                    let rule = v2::Rule {
                        id: args.id,
                        cwd: args.dir.unwrap_or_default(),
                        remote: args.remote.unwrap_or_default(),
                        node: args.node.unwrap_or_default(),
                        labels: args.labels.into_iter().collect(),
                        person: args.person.unwrap_or_default(),
                        everyone: args.everyone,
                        ..Default::default()
                    };
                    let ask = v2::SetRuleRequest { rule: Some(rule), dry_run };
                    let r = hub.ask(ask, |c, r| async move { c.labels().set_rule(r).await }).await?;
                    forms::Filed { rule: id, gain: Some(r.filed), lose: r.cleared, dry_run }
                };
                out.say(&form, || {
                    let gain = form.gain.map(|n| format!("{n} sessions gain or change a label, ")).unwrap_or_default();
                    let not = if dry_run { " (it is not set)" } else { "" };
                    format!("{}: {gain}{} lose one{not}", name(&form.rule), form.lose)
                });
                Ok(code::DONE)
            }
            Self::Node(With { args, to }) => {
                let since = args.health.as_deref().map(since).transpose()?;
                let (hub, out) = at(to).await?;
                node(out, &hub, args, since).await
            }
            Self::Mcp(args) => mcp::serve(args).await,
        }
    }
}

/// What a start and a fork have alike.
fn how(mut start: saarthi_client::Start, prompt: Option<String>, how: args::How) -> (saarthi_client::Start, Waits) {
    start = start.labels(how.labels);
    if let Some(p) = prompt {
        start = start.prompt(p);
    }
    if how.create {
        start = start.create();
    }
    if let Some(m) = said(how.mode) {
        start = start.mode(forms::mode(&m));
    }
    if let Some(m) = said(how.model) {
        start = start.model(m);
    }
    if let Some(a) = how.account.pick() {
        start = start.account(a);
    }
    if let Some(p) = said(how.profile) {
        start = start.profile(p);
    }
    if let Some(id) = how.request_id {
        start = start.request_id(id);
    }
    if how.system_prompt.is_some() || !how.allow_tools.is_empty() || !how.forbid_tools.is_empty() {
        start = start.bounds(v2::Bounds {
            system_prompt: how.system_prompt.unwrap_or_default(),
            allowed_tools: how.allow_tools,
            disallowed_tools: how.forbid_tools,
        });
    }
    (start, how.waits)
}

/// Says which session it became, and waits for its turn when that was asked.
async fn begun(out: Out, mut s: Session, waits_for: Waits) -> Did {
    out.beside(s.note());
    if waits_for.any() {
        // It is there from now on, whatever becomes of the wait.
        out.beside(s.id());
        return waits(out, &mut s, waits_for).await;
    }
    let form = forms::started(&s);
    for (files, what) in
        [(&form.memory_added, "added to the project's memory"), (&form.memory_kept, "kept as they were")]
    {
        if !files.is_empty() {
            out.beside(&format!("{what}: {}", files.join(", ")));
        }
    }
    out.say(&form, || form.session.clone());
    Ok(code::DONE)
}

async fn within<T>(seconds: Option<u64>, what: impl Future<Output = T>) -> Option<T> {
    match seconds {
        Some(s) => tokio::time::timeout(Duration::from_secs(s), what).await.ok(),
        None => Some(what.await),
    }
}

/// The time is over, and how it stood then: of a hub that is not heard nobody can say.
fn time_over(away: &Cell<Option<Instant>>, stands: String) -> Broken {
    let words = match away.get() {
        Some(since) => format!("no answer in time: the hub has not been heard for {} s", since.elapsed().as_secs()),
        None => stands,
    };
    Broken::new("timeout", words, code::TIME_OVER)
}

async fn waits(out: Out, s: &mut Session, of: Waits) -> Did {
    let away = Cell::new(None);
    let waited = match of.until {
        Some(Until::Request) => {
            let looks = s.clone();
            let turn = async {
                tokio::select! {
                    came = s.wait_or_asked() => came,
                    never = tells(out, looks, false, &away) => never,
                }
            };
            within(of.timeout, turn).await
        }
        _ => {
            let looks = s.clone();
            let turn = async {
                tokio::select! {
                    turn = s.wait() => turn.map(Waited::Turn),
                    never = tells(out, looks, true, &away) => never,
                }
            };
            within(of.timeout, turn).await
        }
    };
    match waited {
        None => Err(time_over(&away, format!("{} is still at it", s.id())).of(s)),
        Some(Err(e)) => Err(Broken::from(e).of(s)),
        Some(Ok(Waited::Turn(t))) => {
            let (end, agents) = (t.end, t.agents);
            let form = forms::turn(s, t);
            if end != saarthi_client::facts::Reason::Done {
                let why = form.error.as_ref().map(|e| format!(": {e}")).unwrap_or_default();
                out.beside(&format!("{}{why}", form.end.as_deref().unwrap_or("over")));
            }
            if agents > 0 {
                out.beside(&format!("{agents} agent{} at work", if agents == 1 { "" } else { "s" }));
            }
            out.say(&form, || form.reply.clone().unwrap_or_default());
            Ok(if end == saarthi_client::facts::Reason::Done { code::DONE } else { code::BROKEN_OFF })
        }
        Some(Ok(Waited::Asked(r))) => {
            let form = forms::Asked { session: s.id().into(), request: r.into(), cursor: cursor(s.place()) };
            out.beside(&waits_for(&form.request));
            out.say(&form, || form.request.id.clone());
            Ok(code::FOR_A_PERSON)
        }
    }
}

/// While something is waited for: says that the hub is not heard, and when it is again; and, of `requests`, each time that the
/// session waits for a person, and for what. It does not end.
async fn tells<T>(out: Out, s: Session, requests: bool, away: &Cell<Option<Instant>>) -> Result<T, Failure> {
    let mut watch = s.hub().watch(v2::Filter { session: s.id().into(), ..Default::default() });
    let mut told = std::collections::HashSet::new();
    while let Some(Ok(change)) = watch.next().await {
        match change {
            Change::Request(r) if requests && told.insert(r.id.clone()) => out.beside(&waits_for(&r.into())),
            Change::Away(why) => {
                away.set(Some(Instant::now()));
                out.beside(&format!("{why}; it is waited for"));
            }
            Change::Ready if away.take().is_some() => out.beside("the hub is back"),
            _ => {}
        }
    }
    std::future::pending().await
}

/// At most so much of a line that is not all there is.
const LINE: usize = 200;

/// The first line, and how much more there is.
fn first_line(text: &str) -> (String, String) {
    let line = text.lines().next().unwrap_or_default();
    let shown: String = line.chars().take(LINE).collect();
    let (chars, lines) = (line.chars().count() - shown.chars().count(), text.lines().count().saturating_sub(1));
    let some = |n: usize, what: &str| (n > 0).then(|| format!("{n} more {what}{}", if n == 1 { "" } else { "s" }));
    let more: Vec<_> = some(chars, "character").into_iter().chain(some(lines, "line")).collect();
    (shown, more.join(" and "))
}

/// `waits for a person: Bash: make deploy (saarthi allow r_1)`. What is not all of it says so: it is allowed whole.
fn waits_for(r: &forms::Request) -> String {
    if let Some(q) = r.questions.first() {
        let more = if r.questions.len() > 1 { format!(" and {} more", r.questions.len() - 1) } else { String::new() };
        return format!("waits for a person: {}{more} (saarthi answer {} …)", q.text, r.id);
    }
    let outside = if r.sandbox_off == Some(true) { " without its sandbox" } else { "" };
    let tool = r.tool.as_deref().unwrap_or("a call").to_string() + outside;
    match first_line(&r.whole()) {
        (line, _) if line.is_empty() => format!("waits for a person: {tool} (saarthi allow {})", r.id),
        (line, more) if more.is_empty() => format!("waits for a person: {tool}: {line} (saarthi allow {})", r.id),
        (line, more) => {
            format!("waits for a person: {tool}: {line} … and {more}: saarthi ls requests (saarthi allow {})", r.id)
        }
    }
}

fn over(out: Out, note: &str) -> Did {
    out.say(&done(note), || if note.is_empty() { "ok".into() } else { format!("ok: {note}") });
    Ok(code::DONE)
}

/// Asks the person, as it cannot be taken back.
fn sure(session: &str) -> Result<(), Broken> {
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return Err(Broken::usage("this deletes it for good: say --yes, as there is no terminal to ask at"));
    }
    let _ = write!(std::io::stderr(), "Delete {} from the hub for good? [y/N] ", crate::plain::plain(session));
    let mut said = String::new();
    let _ = std::io::stdin().read_line(&mut said);
    match said.trim() {
        "y" | "Y" | "yes" => Ok(()),
        _ => Err(Broken::new("other", "nothing was deleted", code::CANNOT)),
    }
}

async fn show(out: Out, s: &Session, args: args::Show, after: Option<v2::Cursor>) -> Did {
    let mut read = s.events();
    if let Some(n) = args.last {
        read = read.last(n);
    }
    if let Some(at) = after {
        read = read.after(at);
    }
    if let Some(a) = args.agent {
        read = read.agent(a);
    }
    if !args.follow {
        for (i, time, at) in items(read).await? {
            say_item(out, forms::item(i, time, &at));
        }
        return Ok(code::DONE);
    }
    let mut events = read.follow();
    loop {
        let e = tokio::select! {
            e = events.next() => e,
            () = out.until_unread() => break,
        };
        let Some(e) = e else { break };
        let e = e?;
        let at = events.place().clone();
        for f in e.facts {
            if let Some(i) = f.body.and_then(said_by) {
                say_item(out, forms::item(i, e.time_ms, &at));
            }
        }
    }
    Ok(code::DONE)
}

/// Every item once, with all that was said of it, in the order in which they began.
pub(super) async fn items(
    read: saarthi_client::Read<saarthi_client::facts::Event>,
) -> Result<Vec<(saarthi_client::facts::Item, i64, v2::Cursor)>, Failure> {
    let mut all: Vec<(saarthi_client::facts::Item, i64, v2::Cursor)> = Vec::new();
    let mut by: HashMap<String, usize> = HashMap::new();
    let mut reading = 0;
    for e in read.all().await? {
        for f in e.facts {
            if let Some(Body::Before(b)) = &f.body {
                reading = b.reading;
            }
            if let Some(i) = f.body.and_then(said_by) {
                {
                    let at = v2::Cursor { seq: e.seq, reading, record: e.from_record.clone(), ..Default::default() };
                    match by.get(&i.id) {
                        Some(n) => {
                            more(&mut all[*n].0, i);
                            all[*n].2 = at;
                        }
                        None => {
                            by.insert(i.id.clone(), all.len());
                            all.push((i, e.time_ms, at));
                        }
                    }
                }
            }
        }
    }
    Ok(all)
}

/// What a fact says to whoever reads the conversation: an item, or why a turn failed, which no item has.
fn said_by(body: Body) -> Option<saarthi_client::facts::Item> {
    match body {
        Body::Item(i) => Some(i),
        Body::Turn(saarthi_client::facts::Turn { id, ended: Some(end) }) if !end.error.is_empty() => {
            Some(saarthi_client::facts::Item {
                id: format!("end-{id}"),
                role: saarthi_client::facts::Role::Notice.into(),
                text: end.error,
                ..Default::default()
            })
        }
        _ => None,
    }
}

/// Said again an item has the fields that it adds, and leaves the others.
fn more(was: &mut saarthi_client::facts::Item, new: saarthi_client::facts::Item) {
    if new.role != 0 {
        was.role = new.role;
    }
    if !new.text.is_empty() {
        was.text = new.text;
    }
    if !new.parent.is_empty() {
        was.parent = new.parent;
    }
    was.message = new.message.or(was.message.take());
    was.joined |= new.joined;
    let (Some(old), Some(t)) = (&mut was.tool, &new.tool) else {
        was.tool = new.tool.or(was.tool.take());
        return;
    };
    for (old, new) in [(&mut old.name, &t.name), (&mut old.input, &t.input)] {
        if !new.is_empty() {
            old.clone_from(new);
        }
    }
    for (old, new) in [(&mut old.detail, &t.detail), (&mut old.diff, &t.diff), (&mut old.output, &t.output)] {
        if new.is_some() {
            old.clone_from(new);
        }
    }
    if t.kind != 0 {
        old.kind = t.kind;
    }
    if t.status != ToolStatus::Unspecified as i32 {
        old.status = t.status;
    }
    if !t.questions.is_empty() {
        old.questions.clone_from(&t.questions);
    }
}

fn say_item(out: Out, i: forms::Item) {
    out.say(&i, || {
        let text = i.text.as_deref().unwrap_or_default();
        match (&i.tool, i.role.as_deref()) {
            (Some(t), _) => {
                let how = match t.status.as_deref() {
                    Some("failed") => "  failed",
                    _ => "",
                };
                format!("· {}  {}{how}", t.name, t.input.as_deref().unwrap_or_default())
            }
            (_, Some("user")) => format!("\n> {}\n", text.replace('\n', "\n> ")),
            (_, Some("thinking")) => String::new(),
            _ => text.to_string(),
        }
    });
}

async fn set(out: Out, hub: &Hub, args: args::Set) -> Did {
    let session = args.session;
    let mut notes = Vec::new();
    if let Some(mode) = args.mode {
        let ask = v2::SetModeRequest { session: session.clone(), mode };
        notes.push(hub.ask(ask, |c, r| async move { c.sessions().set_mode(r).await }).await?.note);
    }
    if args.model.is_some() || args.effort.is_some() {
        let (model, effort) = (args.model.unwrap_or_default(), args.effort.unwrap_or_default());
        let ask = v2::SetModelRequest { session: session.clone(), model, effort };
        notes.push(hub.ask(ask, |c, r| async move { c.sessions().set_model(r).await }).await?.note);
    }
    if let Some(account) = args.account.pick() {
        let ask = v2::SetAccountRequest { session, account };
        if hub.ask(ask, |c, r| async move { c.sessions().set_account(r).await }).await?.at_resume {
            notes.push("it has ended, and is under that account from its next resume".into());
        }
    }
    notes.retain(|n| !n.is_empty());
    over(out, &notes.join("; "))
}

async fn tasks(out: Out, hub: &Hub, args: args::Tasks) -> Did {
    let session = args.session;
    match args.id {
        None => {
            for t in hub.session(session).tasks().await? {
                let form = forms::Task::from(t);
                let what = form.command.as_ref().or(form.description.as_ref()).cloned().unwrap_or_default();
                let word = |w: &Option<String>| w.clone().unwrap_or("-".into());
                let code = form.exit_code.map(|c| format!(" {c}")).unwrap_or_default();
                let says = form.first_error.as_ref().or(form.last_line.as_ref());
                let says = says.map(|l| format!("\n    {l}")).unwrap_or_default();
                out.say(&form, || {
                    format!("{}  {}  {}{code}  {what}{says}", form.id, word(&form.kind), word(&form.state))
                });
            }
            Ok(code::DONE)
        }
        Some(task) if args.stop => {
            let ask = v2::StopTaskRequest { session, task };
            let r = hub.ask(ask, |c, r| async move { c.sessions().stop_task(r).await }).await?;
            over(out, &r.note)
        }
        Some(task) => {
            let ask = v2::TaskOutputRequest { session, task: task.clone(), ..Default::default() };
            let r = hub.ask(ask, |c, r| async move { c.sessions().task_output(r).await }).await?;
            if r.truncated {
                out.beside(&format!("(its last {} bytes)", r.output.len()));
            }
            let form = forms::Output { task, output: r.output, truncated: r.truncated };
            out.say(&form, || form.output.trim_end().to_string());
            Ok(code::DONE)
        }
    }
}

async fn answer(hub: &Hub, args: args::Answer) -> Result<(), Broken> {
    let mut answers: Vec<(String, Vec<String>)> = Vec::new();
    for (q, a) in args.questions {
        match answers.iter_mut().find(|(of, _)| *of == q) {
            Some((_, all)) => all.push(a),
            None => answers.push((q, vec![a])),
        }
    }
    if args.request.starts_with("s_") {
        if answers.is_empty() {
            return Err(Broken::usage(
                "a question at a session's terminal is answered with --question \"<question>=<answer>\"",
            ));
        }
        return Ok(hub.session(args.request).answer_at_terminal(answers).await?);
    }
    if answers.is_empty() {
        let open = hub.requests(Default::default()).await?.into_iter().find(|r| r.id == args.request);
        // One that is not open: the hub says who was first.
        let asked = open.and_then(|r| r.tool).unwrap_or_default().questions;
        if !asked.is_empty() && asked.len() != args.answers.len() {
            let all: Vec<_> = asked.iter().map(|q| q.text.as_str()).collect();
            return Err(Broken::usage(format!("it asks {}: {}", asked.len(), all.join(" / "))));
        }
        answers = asked.into_iter().map(|q| q.text).zip(args.answers.into_iter().map(|a| vec![a])).collect();
    }
    Ok(hub.answer(&args.request, answers).await?)
}

/// Whether what `ls` was given to pick by picks among those: passed over, it would seem that these are all.
fn applies(args: &args::Ls) -> Result<(), Broken> {
    let of = &args.of;
    let sessions_only = [
        ("--all", args.all && args.what != What::Nodes),
        ("--ended", args.ended),
        ("--text", args.text.is_some()),
        ("--limit", args.limit.is_some()),
    ];
    let by_session = [
        ("--node", of.node.is_some()),
        ("--dir", of.dir.is_some()),
        ("--by", of.by.is_some()),
        ("--person", of.person.is_some()),
        ("--label", !of.labels.is_empty()),
    ];
    let (what, none) = match args.what {
        What::Sessions => return Ok(()),
        What::Requests => ("requests", &sessions_only[..]),
        What::Nodes => ("nodes", &[&sessions_only[..], &by_session].concat()[..]),
    };
    match none.iter().find(|(_, given)| *given) {
        Some((flag, _)) => Err(Broken::usage(format!("{flag} picks among sessions, and not among {what}"))),
        None => Ok(()),
    }
}

async fn ls(out: Out, hub: &Hub, args: args::Ls) -> Did {
    match args.what {
        What::Nodes => {
            for n in hub.nodes().await?.into_iter().filter(|n| args.all || !n.over) {
                let form = forms::Node::from(n);
                out.say(&form, || node_line(&form));
            }
        }
        What::Requests => {
            let me = me(hub, out).await?;
            for r in hub.requests(filter(args.of, out)).await? {
                let form = forms::Request::from(r);
                let asked: Vec<_> = form.questions.iter().map(|q| q.text.as_str()).collect();
                let what = if asked.is_empty() { form.whole() } else { asked.join("\n") };
                let outside = if form.sandbox_off == Some(true) { " without its sandbox" } else { "" };
                let tool = form.tool.clone().unwrap_or_default() + outside;
                out.say(&form, || {
                    format!(
                        "{}{}  {}  {tool}  {}",
                        others(&form.person, &me),
                        form.id,
                        form.session,
                        what.replace('\n', "\n    ")
                    )
                });
            }
        }
        What::Sessions => {
            let ever = args.all || args.ended || args.text.is_some();
            let life = match (args.ended, ever) {
                (true, _) => v2::Life::Ended,
                (_, true) => v2::Life::Both,
                _ => v2::Life::Live,
            };
            let text = said(args.text).unwrap_or_default();
            let of = v2::Filter { life: life.into(), text, ..filter(args.of, out) };
            let most = args.limit.unwrap_or(if ever { 50 } else { usize::MAX });
            let names = names(hub).await?;
            let (all, more) = sessions(hub, of, most).await?;
            let me = me(hub, out).await?;
            for s in &all {
                let form = forms::session(s.clone(), names.get(&s.node).map(String::as_str));
                out.say(&form, || others(&form.person, &me) + &session_line(&form));
            }
            if more {
                out.beside(&format!("there are more: --limit, now {most}"));
            }
        }
    }
    Ok(code::DONE)
}

/// A hub of 0.30 passes over whose sessions are asked for, and would show everybody's.
async fn knows_whose(hub: &Hub, of: &args::Of) -> Result<(), Broken> {
    match of.person.is_some() && hub.hello().await?.revision < crate::invite::SINCE_0_31 {
        true => Err(Broken::usage("the hub is older than this program, and does not know --person: update the hub")),
        false => Ok(()),
    }
}

/// Whom this acts for. A script is told whose each is, and need not ask.
async fn me(hub: &Hub, out: Out) -> Result<String, Failure> {
    Ok(if out.json { String::new() } else { hub.hello().await?.you.unwrap_or_default().person })
}

/// Whose it is, before a line, when that is somebody else: an admin has everybody's in one list.
fn others(person: &Option<String>, me: &str) -> String {
    person.as_ref().filter(|p| *p != me).map(|p| format!("{p}'s  ")).unwrap_or_default()
}

/// At most so many, and whether there are more.
pub(super) async fn sessions(hub: &Hub, of: v2::Filter, most: usize) -> Result<(Vec<v2::Session>, bool), Failure> {
    let (mut all, mut page) = (Vec::new(), String::new());
    loop {
        let limit = (most - all.len()).min(200) as u32;
        if limit == 0 {
            return Ok((all, true));
        }
        let ask = v2::ListRequest { filter: Some(of.clone()), page, limit };
        let got = hub.ask(ask, |c, r| async move { c.sessions().list(r).await }).await?;
        all.extend(got.found.into_iter().filter_map(|f| f.session));
        page = got.next;
        if page.is_empty() {
            return Ok((all, false));
        }
    }
}

async fn watch(out: Out, hub: &Hub, of: v2::Filter) -> Did {
    let mut names = HashMap::new();
    let mut watch = hub.watch(of);
    loop {
        let change = tokio::select! {
            change = watch.next() => change,
            () = out.until_unread() => break,
        };
        let Some(change) = change else { break };
        let form = match change? {
            Change::Node(n) => {
                names.insert(n.id.clone(), n.name.clone());
                forms::Change::Node(n.into())
            }
            Change::NodeLeft(id) => forms::Change::NodeLeft(id),
            Change::Session(s) => {
                let node = names.get(&s.node).cloned();
                forms::Change::Session(forms::session(s, node.as_deref()))
            }
            Change::Left(id) => forms::Change::Left(id),
            Change::Request(r) => forms::Change::Request(r.into()),
            Change::Closed(c) => forms::Change::Closed(c.into()),
            Change::Draft(d) => forms::Change::Draft(d.into()),
            Change::Ready => forms::Change::Ready(true),
            Change::Away(why) => forms::Change::Away(why),
            // Of a later library: there is no word for it here yet.
            _ => continue,
        };
        if let (forms::Change::Away(why), false) = (&form, out.json) {
            out.beside(&format!("away     {why}"));
            continue;
        }
        out.say(&form, || match &form {
            forms::Change::Node(n) => format!("node     {}", node_line(n)),
            forms::Change::NodeLeft(id) => format!("node     {id}  is out of sight"),
            forms::Change::Session(s) => format!("session  {}", session_line(s)),
            forms::Change::Left(id) => format!("session  {id}  is none of these any more"),
            forms::Change::Request(r) => format!("request  {}  {}", r.session, waits_for(r)),
            forms::Change::Closed(c) => {
                let by = c.by.as_ref().map(|b| format!(" by {b}")).unwrap_or_default();
                format!("closed   {}  {}{by}", c.id, c.decision.as_deref().unwrap_or("over"))
            }
            forms::Change::Draft(_) => String::new(),
            forms::Change::Ready(_) => "ready".into(),
            forms::Change::Away(_) => String::new(),
        });
    }
    Ok(code::DONE)
}

async fn node(out: Out, hub: &Hub, args: args::Node, since: Option<i64>) -> Did {
    use v2::set_node_request::Change;
    let node = args.node;
    let change = match (args.keep_awake.as_deref(), args.account, args.own_login) {
        (Some(on), ..) => Some(Change::KeepAwake(on == "on")),
        (_, Some(a), _) => Some(Change::Account(a)),
        (.., true) => Some(Change::Account("local".into())),
        _ => None,
    };
    if change.is_some() {
        let r = hub
            .ask(v2::SetNodeRequest { node, change, harness: args.agent.unwrap_or_default() }, |c, r| async move {
                c.nodes().set(r).await
            })
            .await?;
        return over(out, &r.note);
    }
    if let Some(since_ms) = since {
        let ask = v2::HealthRequest { node, since_ms };
        for s in hub.ask(ask, |c, r| async move { c.nodes().health(r).await }).await?.samples {
            let form = forms::Sample { time_ms: s.time_ms, metrics: s.metrics.into_iter().collect() };
            let line = || {
                let all: Vec<_> = form.metrics.iter().map(|(k, v)| format!("{k}={v}")).collect();
                format!("{}  {}", form.time_ms, all.join(" "))
            };
            out.say(&form, line);
        }
        return Ok(code::DONE);
    }
    if args.shells {
        for s in hub.ask(v2::ShellsRequest { node }, |c, r| async move { c.nodes().shells(r).await }).await?.shells {
            let form = forms::Shell::from(s);
            out.say(&form, || format!("{}  {}", form.id, name(form.title.as_deref().unwrap_or_default())));
        }
        return Ok(code::DONE);
    }
    let Some(n) = hub.nodes().await?.into_iter().find(|n| n.id == node || n.name == node) else {
        return Err(Failure::NotFound { message: format!("there is no node {node:?} that you may see") }.into());
    };
    let form = forms::Node::from(n);
    out.say(&form, || {
        let profiles: Vec<_> = form.profiles.iter().map(|p| p.name.as_str()).collect();
        let account = form.account.as_deref().unwrap_or("-");
        format!(
            "{}\nid        {}\naccount   {account}\nspawns in {}\nprofiles  {}\nservices  {}",
            node_line(&form),
            form.id,
            form.spawn_roots.join(" "),
            profiles.join(" "),
            form.services.join(" ")
        )
    });
    Ok(code::DONE)
}

fn group(by: &str) -> Result<(v2::GroupBy, String), Broken> {
    use v2::GroupBy::*;
    Ok(match by {
        "node" => (Node, String::new()),
        "account" => (Account, String::new()),
        "model" => (Model, String::new()),
        "directory" => (Directory, String::new()),
        "launcher" => (Launcher, String::new()),
        _ => match by.strip_prefix("label:") {
            Some(key) => (Unspecified, key.into()),
            None => {
                return Err(Broken::usage(format!(
                    "--group {by}: label:<key>, node, account, model, directory or launcher"
                )));
            }
        },
    })
}

// ---- lines for a person

fn pairs(labels: &std::collections::BTreeMap<String, String>) -> String {
    labels.iter().map(|(k, v)| name(&format!("{k}={v}"))).collect::<Vec<_>>().join(" ")
}

/// Each label with who set it, as far as that is known.
fn labels(
    all: &std::collections::BTreeMap<String, String>,
    by: &std::collections::BTreeMap<String, forms::SetBy>,
) -> String {
    let who = |s: &forms::SetBy| match (s.set.as_deref()?, s.by.as_deref()) {
        ("rule", Some(id)) => Some(format!(" (rule {id})")),
        ("rule", None) => Some(" (a rule)".into()),
        (_, by) => by.map(|by| format!(" ({by})")),
    };
    let one = |(k, v): (&String, &String)| name(&format!("{k}={v}{}", by.get(k).and_then(who).unwrap_or_default()));
    all.iter().map(one).collect::<Vec<_>>().join("  ")
}

fn rule_line(r: &forms::Rule) -> String {
    let of = r.dir.as_ref().or(r.remote.as_ref()).cloned().unwrap_or_default();
    let whose = r.person.as_ref().filter(|_| !r.everyone).map_or("everybody's".into(), |p| format!("{p}'s"));
    let on = r.node_id.as_ref().map(|n| format!("  on {n}")).unwrap_or_default();
    format!("{}  {}  {}  {}{}", name(&r.id), name(&of), pairs(&r.labels), name(&whose), name(&on))
}

fn session_line(s: &forms::Session) -> String {
    let title = s.title.as_ref().or(s.first_prompt.as_ref()).and_then(|t| t.lines().next()).unwrap_or_default();
    format!("{}  {}  {}  {}  {}", s.id, s.node, s.state.as_deref().unwrap_or("-"), name(&s.cwd), name(title))
}

fn node_line(n: &forms::Node) -> String {
    let version = n.version.as_deref().unwrap_or("-");
    let seen = n.last_seen_ms.map(|ms| format!(", seen {}", ago(ms, now_ms()))).unwrap_or_default();
    match n.connected {
        true => format!("{}  {version}  connected", name(&n.name)),
        false if n.over => format!("{}  {version}  revoked{seen}", name(&n.name)),
        false => format!("{}  {version}  away{seen}", name(&n.name)),
    }
}

fn about_text(a: &forms::About) -> String {
    let s = &a.session;
    let mut out = session_line(s);
    let labels = labels(&s.labels, &s.labels_by);
    let can = s.can.join(" ");
    let end = s.last_turn.as_ref().and_then(|t| t.error.clone().or(t.end.clone()));
    let pid = a.pid.map(|p| p.to_string());
    let quiet = s.unanswered.as_ref().map(|u| {
        let u = Unanswered { since_ms: u.since_ms.unwrap_or_default(), why: u.why.clone().unwrap_or_default() };
        unanswered_says(&u, now_ms())
    });
    for (what, is) in [
        ("account", s.account.as_deref()),
        ("model", s.model.as_deref()),
        ("mode", s.mode.as_deref()),
        ("profile", s.profile.as_deref()),
        ("whose", s.person.as_deref()),
        ("started by", s.launched_by.as_deref()),
        ("labels", Some(labels.as_str())),
        ("last turn", end.as_deref()),
        ("transcript", a.transcript.as_deref()),
        ("pid", pid.as_deref()),
        ("the model", quiet.as_deref()),
        ("you may", Some(can.as_str())),
    ] {
        if let Some(is) = is.filter(|v| !v.is_empty()) {
            out += &format!("\n{what:<11}{}", name(is));
        }
    }
    out
}

fn account_line(a: &forms::Account) -> String {
    let mut line = a.name.clone();
    if let Some(provider) = a.provider.as_deref().filter(|p| *p != "anthropic") {
        line += &format!("  at {provider}");
    }
    if let Some(person) = &a.person {
        line += &format!("  {person}'s");
    }
    if !a.shared_with.is_empty() {
        line += &format!("  shared with {}", a.shared_with.join(", "));
    }
    if let Some(ms) = a.expires_ms {
        line += &format!("  expires {}", date(ms));
    }
    if let Some(m) = &a.default_model {
        line += &format!("  model {m}");
    }
    for w in &a.windows {
        if let Some(p) = w.used_percent {
            line += &format!("  {} {p:.0}%", w.name);
        }
    }
    line
}

fn group_line(g: &forms::Group) -> String {
    let name = if g.total { "total".into() } else { name(g.key.as_deref().unwrap_or("(none)")) };
    let (active, output) = (span(g.active_ms), amount(g.tokens.output));
    format!("{name:<28} {:>5} {:>6} {active:>9} {output:>7}", g.sessions, g.turns)
}
