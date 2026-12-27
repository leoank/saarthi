//! Each command, carried out.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use saarthi_client::{Client, Token};
use saarthi_proto::control::v1::*;
use saarthi_proto::event::v1::{AnswerValue, Answers, Deny, Resolution, resolution};

use super::args::{Admin, Ctl, since_ms};
use super::config::read_secret;
use super::print::{
    account_line, print_policies, profile_word, quota_line, refusal_line, report, rule_line, stats_table,
};

/// What `ctl` asks of quotas and of sharing, which only `saarthi.control.v2` has.
async fn quotas(hub: saarthi_client::Hub, cmd: Ctl) -> Result<()> {
    use saarthi_proto::control::v2;
    match cmd {
        Ctl::SetQuota { account, whom, much, zone, only_warn, id } => {
            let (most, period) = much.pick()?;
            let here = || jiff::tz::TimeZone::system().iana_name().unwrap_or("UTC").to_string();
            let (whom, period, zone) = (Some(whom.pick()), period.into(), zone.unwrap_or_else(here));
            let quota =
                v2::Quota { id, account, whom, period, most, zone, only_warns: only_warn, ..Default::default() };
            let ask = v2::SetQuotaRequest { quota: Some(quota) };
            let set = hub.act(ask, |c, r| async move { c.quotas().set(r).await }).await?;
            println!("{}", quota_line(&set));
            if set.most < 5.0 && matches!(set.period(), v2::quota::Period::SevenDays | v2::quota::Period::FiveHours) {
                eprintln!("the account says whole percents, so one under 5 is held only roughly");
            }
        }
        Ctl::Share { account, person, end } => {
            let has = |q: &v2::Quota| {
                q.account == account && matches!(&q.whom, Some(v2::quota::Whom::Person(p)) if *p == person)
            };
            let limited = end
                && hub
                    .ask(v2::ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await })
                    .await?
                    .quotas
                    .iter()
                    .any(has);
            let whose = person.clone();
            let ask = v2::ShareAccountRequest { name: account, person, ends: end };
            let now = hub.ask(ask, |c, r| async move { c.accounts().share(r).await }).await?;
            match now.shared_with.join(", ") {
                all if all.is_empty() => println!("{} is shared with nobody", now.name),
                all => println!("{} is shared with {all}", now.name),
            }
            if limited {
                println!("{whose}'s limit on it is removed");
            }
        }
        Ctl::Admin(Admin::Onboard { person, role }) => {
            let ask = v2::OnboardRequest { name: person.clone(), role: role.clone() };
            hub.ask(ask, |c, r| async move { c.admin().onboard(r).await }).await?;
            eprintln!("{person} is a {role} here now. The link is for their passkey, good once and for a day:");
            let kind = Some(v2::invite_request::Kind::Person(person.clone()));
            let ask = v2::InviteRequest { kind, ..Default::default() };
            let link = hub.ask(ask, |c, r| async move { c.admin().invite(r).await }).await?.link;
            println!("{link}");
        }
        Ctl::Admin(Admin::Offboard { person, .. }) => {
            let ask = v2::OffboardRequest { name: person.clone() };
            hub.ask(ask, |c, r| async move { c.admin().offboard(r).await }).await?;
            println!("{person} is offboarded");
        }
        Ctl::RemoveQuota { id } => {
            hub.ask(v2::RemoveQuotaRequest { id }, |c, r| async move { c.quotas().remove(r).await }).await?;
            println!("ok");
        }
        _ => {
            let r = hub.ask(v2::ListQuotasRequest {}, |c, r| async move { c.quotas().list(r).await }).await?;
            r.quotas.iter().for_each(|q| println!("{}", quota_line(q)));
            for u in r.unread {
                eprintln!(
                    "{}: {} answers of the last 32 days could not be read and are not counted",
                    u.account, u.answers
                );
            }
        }
    }
    Ok(())
}

pub async fn run(route: &crate::route::Route, token: Token, cmd: Ctl) -> Result<()> {
    if let Ctl::Pair { phone_token_file, address, name, tailnet_key_file, link } = cmd {
        return pair(route, &phone_token_file, address, &name, tailnet_key_file.as_deref(), link).await;
    }
    if matches!(cmd, Ctl::Quotas | Ctl::Share { .. } | Ctl::SetQuota { .. } | Ctl::RemoveQuota { .. })
        || matches!(cmd, Ctl::Admin(Admin::Onboard { .. } | Admin::Offboard { .. }))
    {
        return quotas(saarthi_client::Hub::over(route.channel().await?, token), cmd).await;
    }
    let mut c = route.client(&token).await?;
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
                    let names: Vec<_> = n.profiles.iter().map(profile_word).collect();
                    format!("  profiles: {}", names.join(", "))
                };
                let account = if n.default_claude_token.is_empty() {
                    String::new()
                } else {
                    format!("  default account: {}", n.default_claude_token)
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
                let app = n.app.split_once(':').map(|(_, a)| format!("  app: {a}")).unwrap_or_default();
                println!(
                    "{}  {}  {}  {state}{app}{roots}{profiles}{services}{account}{tailnet}",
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
                    // On a line of its own: the seq is the second word of the one before.
                    if r.agents > 0 {
                        eprintln!("{}", saarthi_core::agents::agents_at_work(r.agents));
                    }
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
        Ctl::Spawn { node, cwd, prompt, create, model, permission_mode, profile, account, labels } => {
            let node_id = c.node_id(&node).await?;
            let req = SpawnRequest {
                node_id,
                cwd,
                prompt,
                model,
                create,
                permission_mode,
                profile,
                claude_token: account.pick(),
                labels: labels.into_iter().collect(),
            };
            let r = c.spawn(req).await?.into_inner();
            if !r.ok {
                bail!("refused: {}", r.error);
            }
            println!("{}", r.session_id);
        }
        Ctl::Resume { node, session_id, prompt, model, account } => {
            let node_id = c.node_id(&node).await?;
            let req = ResumeRequest { node_id, session_id, prompt, model, claude_token: account.pick() };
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
            account,
        } => {
            let req = ForkRequest {
                node_id: c.node_id(&node).await?,
                session_id,
                to_node_id: c.node_id(&to_node).await?,
                cwd,
                create,
                prompt,
                model,
                claude_token: account.pick(),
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
        Ctl::Accounts => {
            let r = c.list_claude_tokens(ListClaudeTokensRequest {}).await?;
            for t in r.into_inner().tokens {
                println!("{}", account_line(&t, saarthi_node::outbox::now_ms()));
            }
        }
        Ctl::AccountExpiry { name, date } => {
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
                println!("{}", account_line(&t, saarthi_node::outbox::now_ms()));
            }
        }
        Ctl::AccountModel { name, model } => {
            let model = if model == "clear" { String::new() } else { model };
            let req = SetClaudeTokenModelRequest { name, model };
            let r = c.set_claude_token_model(req).await?;
            for t in r.into_inner().tokens {
                println!("{}", account_line(&t, saarthi_node::outbox::now_ms()));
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
        Ctl::DefaultAccount { node, name, own_login: _ } => {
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
                let first = h.first_prompt.lines().next().unwrap_or_default();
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
        Ctl::SwitchAccount { node, session_id, account } => {
            let node_id = c.node_id(&node).await?;
            let r = c
                .switch_account(SwitchAccountRequest { node_id, session_id, claude_token: account })
                .await?
                .into_inner();
            report(r)?;
        }
        Ctl::Admin(Admin::Onboard { .. } | Admin::Offboard { .. })
        | Ctl::Pair { .. }
        | Ctl::Quotas
        | Ctl::Share { .. }
        | Ctl::SetQuota { .. }
        | Ctl::RemoveQuota { .. } => {
            unreachable!("pairing is handled before connecting")
        }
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

pub(super) async fn resolve(
    c: &mut Client,
    node: &str,
    pending_id: String,
    decision: resolution::Decision,
) -> Result<()> {
    let node_id = c.node_id(node).await?;
    let req = ResolveRequest { node_id, resolution: Some(Resolution { pending_id, decision: Some(decision) }) };
    report(c.resolve(req).await?.into_inner())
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
    if !address.contains("://") {
        bail!("say with --address where the phone reaches the hub");
    }
    // The phone's token, tried from here: a wrong one is better found now than on the phone.
    let check = async {
        let mut c = route.client(&token.as_str().into()).await?;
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
    println!("{}", crate::invite::qr(&link)?);
    eprintln!(
        "Scan this with the phone's camera and open it in saarthi. It holds the hub's token{}: show it to no one else.",
        if key.is_some() { " and a tailnet key" } else { "" }
    );
    if show {
        println!("{link}");
    }
    Ok(())
}
