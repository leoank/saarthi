//! `saarthi.control.v1`, as the apps and terminals of 0.29 speak it: what each call was asked, handed to the
//! hub's functions, and their answer in its words. It goes when the last client here speaks v2.

use std::time::Duration;

use saarthi_proto::control::v1::control_service_server::ControlService;
use saarthi_proto::control::v1::*;
use saarthi_proto::control::v2;
use saarthi_proto::event::v2::{Event, Reason};
use saarthi_proto::node::v2::open_tunnel::What;
use saarthi_proto::node::v2::tunnel_down::Body as Down;
use saarthi_proto::node::v2::tunnel_up::Body as Up;
use saarthi_proto::node::v2::{CommandResult, ExecOut, HttpHeader, HttpStatus, TerminalIn, TerminalOut};
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use tokio_stream::StreamExt;
use tonic::{Request, Response, Status};

use super::events::{After, Span, Waited};
use super::{Attempt, Begin, Begun, Beside, Onward, Outgoing, Stream_, async_stream, filter, internal};
use crate::authz::Res;
use crate::db::Filter;
use crate::labels::Rule;
use crate::live::News;
use crate::node_service::{Hub, now_ms};
use crate::who::Who;

/// A draft names a session by both its ids, or the new-session form by neither; one id
/// alone would skip the session's check (pre-review T8).
fn draft_ids(node_id: &str, session_id: &str) -> Result<(), Status> {
    if node_id.is_empty() != session_id.is_empty() {
        return Err(Status::invalid_argument(
            "a draft names a session by its node and id, or the new-session form by neither",
        ));
    }
    Ok(())
}

fn response(r: CommandResult) -> Response<CommandResponse> {
    Response::new(CommandResponse {
        ok: r.ok,
        error: r.error,
        note: r.note,
        queued: !r.queued.is_empty(),
        memory_added: r.memory_added,
        memory_kept: r.memory_kept,
        ..Default::default()
    })
}

/// The answer to a start, with the id of what it made.
fn started(b: Begun) -> Response<CommandResponse> {
    let mut response = response(b.result);
    if response.get_ref().ok {
        response.get_mut().session_id = b.id;
    }
    response
}

fn group(g: v2::Group) -> StatsGroup {
    let counts = |t: v2::Tokens| TokenCounts {
        input: t.input,
        output: t.output,
        cache_read: t.cache_read,
        cache_write: t.cache_write,
    };
    let splits = |all: Vec<v2::Split>| {
        let split = |s: v2::Split| {
            let t = s.tokens.unwrap_or_default();
            StatsSplit { key: s.key, messages: t.messages, tokens: Some(counts(t)) }
        };
        all.into_iter().map(split).collect()
    };
    let (tokens, turns) = (g.tokens.unwrap_or_default(), g.turns.unwrap_or_default());
    StatsGroup {
        key: g.key,
        sessions: g.sessions,
        messages: tokens.messages,
        tokens: Some(counts(tokens)),
        subagents: g.subagents.map(counts),
        by_account: splits(g.by_account),
        by_model: splits(g.by_model),
        by_effort: splits(g.by_effort),
        turns: turns.count,
        active_ms: turns.active_ms,
        peer_turns: turns.of_peers,
        wall_ms: g.wall_ms,
        turn_ms_p50: turns.ms_p50,
        turn_ms_p90: turns.ms_p90,
        turn_ms_max: turns.ms_max,
        turn_messages_p90: turns.messages_p90,
        turn_tool_uses_p90: turns.tool_uses_p90,
        turn_output_p90: turns.output_p90,
        tool_uses: g.tool_uses,
        first_ms: g.first_ms,
        last_ms: g.last_ms,
    }
}

/// What there is to read is the whole answer, so a node's refusal is a failure.
fn read(r: CommandResult) -> Result<CommandResult, Status> {
    if r.ok { Ok(r) } else { Err(Status::failed_precondition(r.error)) }
}

/// What a client sends, where a message of v1 may say two things.
fn apart<T: Send + 'static>(
    mut from: impl tokio_stream::Stream<Item = Result<T, Status>> + Send + Unpin + 'static,
    parts: fn(T) -> [Option<Down>; 2],
) -> Stream_<Down> {
    async_stream(move |tx| async move {
        while let Some(m) = from.next().await {
            let all = match m {
                Ok(m) => parts(m).map(|p| p.map(Ok)),
                Err(e) => [Some(Err(e)), None],
            };
            for m in all.into_iter().flatten() {
                if tx.send(m).await.is_err() {
                    return;
                }
            }
        }
    })
}

/// The window's size of a message that has one.
fn size(m: &TerminalIn) -> Option<v2::Size> {
    let size = v2::Size { cols: m.cols, rows: m.rows, width_px: m.width_px, height_px: m.height_px };
    (m.cols > 0 && m.rows > 0).then_some(size)
}

impl Hub {
    /// The accounts `client` may see, by name with their dates and usage.
    async fn token_list(&self, client: &Who) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let tokens = self.accounts_for(client).await?.into_iter().map(|a| {
            let w = a.windows.unwrap_or_default();
            ClaudeToken {
                name: a.name,
                first_seen_ms: a.first_seen_ms,
                expires_ms: a.expires_ms,
                expiry_set: a.expiry_set,
                usage_ms: w.time_ms,
                five_hour_pct: w.five_hour_pct,
                five_hour_resets_s: w.five_hour_resets_s,
                seven_day_pct: w.seven_day_pct,
                seven_day_resets_s: w.seven_day_resets_s,
                default_model: a.default_model,
            }
        });
        Ok(Response::new(ListClaudeTokensResponse { tokens: tokens.collect() }))
    }

    async fn policy_list(&self) -> Result<Response<ListPoliciesResponse>, Status> {
        let (bootstrap, bootstrap_source) = self.authz.bootstrap();
        let stored = self.stored_policies().await?;
        Ok(Response::new(ListPoliciesResponse { bootstrap, bootstrap_source, stored }))
    }

    async fn rule_list(&self, client: &Who, applied: u32) -> Result<Response<ListLabelRulesResponse>, Status> {
        // The others it has no words for.
        let rules = self.rules(client).await?.into_iter();
        let rules = rules.filter(Rule::is_simple);
        let rule = |r: Rule| LabelRule {
            id: r.id,
            cwd_prefix: r.cwd,
            labels: r.labels.into_iter().collect(),
            set_by: r.set_by,
            set_ms: r.set_ms,
        };
        Ok(Response::new(ListLabelRulesResponse { rules: rules.map(rule).collect(), applied }))
    }
}

#[tonic::async_trait]
impl ControlService for Hub {
    async fn list_nodes(&self, request: Request<ListNodesRequest>) -> Result<Response<ListNodesResponse>, Status> {
        let client = self.client(&request)?;
        let tailnet = request
            .extensions()
            .get::<saarthi_tailnet::Remote>()
            .map(|r| r.tailnet_name().to_string())
            .unwrap_or_default();
        let mut nodes = Vec::new();
        for row in self.nodes_for(&client).await? {
            nodes.push(self.node_view(row).await);
        }
        Ok(Response::new(ListNodesResponse { nodes, tailnet, you: client.launcher() }))
    }

    async fn list_sessions(
        &self,
        request: Request<ListSessionsRequest>,
    ) -> Result<Response<ListSessionsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let ended = (!r.include_ended).then_some(false);
        let filter = Filter { node: r.node_id, ended, ..filter(r.launched_by, r.labels)? };
        let mut sessions = self.db.sessions(&filter).await.map_err(internal)?;
        sessions.retain(|s| self.sees(&client, s));
        Ok(Response::new(ListSessionsResponse { sessions }))
    }

    async fn list_pending(
        &self,
        request: Request<ListPendingRequest>,
    ) -> Result<Response<ListPendingResponse>, Status> {
        let client = self.client(&request)?;
        let open = self.open_requests(&client).await?.into_iter();
        let pending = open.map(|(node_id, request)| PendingOnNode { node_id, request: Some(request) }).collect();
        Ok(Response::new(ListPendingResponse { pending }))
    }

    type WatchStream = Stream_<Update>;

    async fn watch(&self, request: Request<WatchRequest>) -> Result<Response<Self::WatchStream>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let filter = filter(r.launched_by, r.labels)?;
        let mut updates = self.live.subscribe();
        let authz = self.authz.clone();
        let (tokens, db) = (self.client_tokens.clone(), self.db.clone());
        let person_of = move |client: &str| tokens.person_of(client).unwrap_or_else(|| client.to_string());
        let stream = async_stream(move |tx| async move {
            // Only what the client may see (ADR-0081): a node it may view, a session or a
            // request on a session it may view.
            let sees = |node: &str, session: &str| {
                authz.allows(&client, "ViewSession", Res::Session { node, id: session }, json!({}))
            };
            loop {
                let news = updates.recv().await;
                let update = match news {
                    Ok(News::Is(update)) => Ok(*update),
                    // Which v1 has no word for.
                    Ok(News::Gone(_) | News::Waits(_) | News::Rights | News::Mark(_)) => continue,
                    Err(e) => Err(e),
                };
                match update {
                    // Sessions the filter leaves out are not sent; nodes and requests are.
                    Ok(Update { body: Some(update::Body::Session(s)) })
                        if !filter.matches(&s) || !sees(&s.node_id, &s.id) => {}
                    Ok(Update { body: Some(update::Body::Node(n)) })
                        if !authz.allows(&client, "ViewNode", Res::Node(&n.id), json!({})) => {}
                    Ok(Update { body: Some(update::Body::Pending(p)) })
                        if !sees(&p.node_id, p.request.as_ref().map(|r| r.session_id.as_str()).unwrap_or_default()) => {
                    }
                    // Of which session it is says the record.
                    Ok(Update { body: Some(update::Body::PendingClosed(c)) })
                        if !match db.request(c.closed.as_ref().map_or("", |c| &c.pending_id)).await {
                            Ok(Some(r)) => sees(&r.node, &r.session),
                            _ => false,
                        } => {}
                    // A session's draft to those who see it; a new-session form's to its person's clients.
                    Ok(Update { body: Some(update::Body::Draft(d)) })
                        if (d.node_id.is_empty() && d.session_id.is_empty() && person_of(&d.by) != client.person())
                            || (!d.session_id.is_empty() && !sees(&d.node_id, &d.session_id)) => {}
                    Ok(u) => {
                        if tx.send(Ok(u)).await.is_err() {
                            return;
                        }
                    }
                    // A client too slow for the stream lists again and resubscribes.
                    Err(RecvError::Lagged(n)) => {
                        tracing::info!(%client, missed = n, "watcher lagged");
                        let _ = tx.send(Err(Status::data_loss("missed updates; list again"))).await;
                        return;
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
        Ok(Response::new(stream))
    }

    type NotificationsStream = Stream_<Notification>;

    async fn notifications(
        &self,
        request: Request<NotificationsRequest>,
    ) -> Result<Response<Self::NotificationsStream>, Status> {
        let client = self.client(&request)?;
        let pushes = self.pushes(&client).await?;
        Ok(Response::new(Box::pin(pushes.map(|p| p.map(|push_json| Notification { push_json })))))
    }

    type StreamSessionStream = Stream_<Event>;

    async fn stream_session(
        &self,
        request: Request<StreamSessionRequest>,
    ) -> Result<Response<Self::StreamSessionStream>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let from = Span {
            after: r.after_seq,
            reading: r.reading,
            before: r.before_seq,
            tail: r.tail,
            agent: r.agent,
            ends: false,
        };
        self.events(&client, &r.node_id, &r.session_id, from).await.map(Response::new)
    }

    async fn await_turn(&self, request: Request<AwaitTurnRequest>) -> Result<Response<AwaitTurnResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let timeout = Duration::from_secs(match r.timeout_s {
            0 => 300,
            n => n.min(3600).into(),
        });
        let from = Some(r.after_seq).filter(|seq| *seq > 0).map(|seq| After { seq, ..Default::default() });
        let (after, waited) = self.await_end(&client, &r.node_id, &r.session_id, from, false, timeout).await?;
        let Waited::For(t) = waited else {
            return Ok(Response::new(AwaitTurnResponse { seq: after.seq, ..Default::default() }));
        };
        let how = t.end.as_ref().map_or("ended", |end| match end.reason() {
            Reason::Done | Reason::Unspecified => "stopped",
            Reason::Interrupted => "interrupted",
            Reason::Error => "error",
            Reason::Killed => "killed",
            Reason::Ended => "ended",
        });
        let end = t.end.unwrap_or_default();
        Ok(Response::new(AwaitTurnResponse {
            done: true,
            end: how.into(),
            reply: end.reply,
            error: end.error,
            seq: t.seq,
            time_ms: t.time_ms,
            agents: t.agents,
        }))
    }

    async fn get_health(&self, request: Request<GetHealthRequest>) -> Result<Response<GetHealthResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let samples = self.health(&client, &r.node_id, r.since_ms).await?;
        Ok(Response::new(GetHealthResponse { samples }))
    }

    async fn resolve(&self, request: Request<ResolveRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let to = r.resolution.ok_or_else(|| Status::invalid_argument("no resolution"))?;
        self.resolve_request(&client, &r.node_id, &to.pending_id, to.decision).await.map(response)
    }

    async fn prompt(&self, request: Request<PromptRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let out = Outgoing { text: r.text, queue: r.queue, attachments: r.attachments };
        self.send_prompt(&client, &r.node_id, &r.session_id, &Attempt::new(), out).await.map(response)
    }

    async fn answer_question(
        &self,
        request: Request<AnswerQuestionRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.answer_open_question(&client, &r.node_id, &r.session_id, r.answers).await.map(response)
    }

    async fn interrupt(&self, request: Request<InterruptRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.interrupt_session(&client, &r.node_id, &r.session_id, &Attempt::new(), r.then_prompt).await.map(response)
    }

    async fn delete_session(
        &self,
        request: Request<DeleteSessionRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.delete(&client, &r.node_id, &r.session_id).await.map(response)
    }

    async fn session_about(
        &self,
        request: Request<SessionAboutRequest>,
    ) -> Result<Response<SessionAboutResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.about(&client, &r.node_id, &r.session_id).await.map(Response::new)
    }

    async fn set_model(&self, request: Request<SetModelRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.set_session_model(&client, &r.node_id, &r.session_id, r.model, r.effort).await.map(response)
    }

    async fn set_permission_mode(
        &self,
        request: Request<SetPermissionModeRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.set_session_mode(&client, &r.node_id, &r.session_id, r.mode).await.map(response)
    }

    async fn switch_account(
        &self,
        request: Request<SwitchAccountRequest>,
    ) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        if r.claude_token.is_empty() {
            return Err(Status::invalid_argument("name one of the hub's accounts to move the session to"));
        }
        self.move_session(&client, &r.node_id, &r.session_id, &r.claude_token).await.map(response)
    }

    async fn task_output(&self, request: Request<TaskOutputRequest>) -> Result<Response<TaskOutputResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let result = read(self.read_task(&client, &r.node_id, &r.session_id, r.task_id, String::new()).await?)?;
        Ok(Response::new(TaskOutputResponse { output: result.output, truncated: result.truncated }))
    }

    async fn stop_task(&self, request: Request<StopTaskRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.end_task(&client, &r.node_id, &r.session_id, r.task_id).await.map(response)
    }

    async fn unqueue(&self, request: Request<UnqueueRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.unqueue_prompt(&client, &r.node_id, &r.session_id, r.queued_id, r.send).await.map(response)
    }

    async fn kill(&self, request: Request<KillRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.kill_session(&client, &r.node_id, &r.session_id).await.map(response)
    }

    async fn list_shells(&self, request: Request<ListShellsRequest>) -> Result<Response<ListShellsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let result = read(self.shells(&client, &r.node_id).await?)?;
        Ok(Response::new(ListShellsResponse { shells: result.shells }))
    }

    async fn kill_shell(&self, request: Request<KillShellRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.end_shell(&client, &r.node_id, r.shell_id).await.map(response)
    }

    async fn spawn(&self, request: Request<SpawnRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let begin = Begin {
            node: r.node_id,
            cwd: r.cwd,
            create: r.create,
            prompt: r.prompt,
            model: r.model,
            profile: r.profile,
            account: r.claude_token,
            harness: String::new(),
            was: Default::default(),
            beside: Beside { labels: r.labels, mode: r.permission_mode, ..Default::default() },
        };
        self.begin(&client, &Attempt::new(), begin).await.map(started)
    }

    async fn fork(&self, request: Request<ForkRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        self.fork_session(&client, &Attempt::new(), request.into_inner(), Default::default(), None).await.map(started)
    }

    async fn resume(&self, request: Request<ResumeRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let on = Onward {
            node: r.node_id,
            session: r.session_id,
            prompt: r.prompt,
            model: r.model,
            account: r.claude_token,
            extras: None,
        };
        self.resume_session(&client, &Attempt::new(), on).await.map(started)
    }

    async fn set_labels(&self, request: Request<SetLabelsRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let labels = self.label_sessions(&client, &[(r.node_id, r.session_id)], &r.set, &r.remove).await?;
        let shown: std::collections::BTreeMap<_, _> = labels.iter().flatten().collect();
        let note = shown.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
        Ok(Response::new(CommandResponse { ok: true, note, ..Default::default() }))
    }

    async fn get_draft(&self, request: Request<GetDraftRequest>) -> Result<Response<Draft>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        draft_ids(&r.node_id, &r.session_id)?;
        self.draft(&client, &r.node_id, &r.session_id).await.map(Response::new)
    }

    async fn set_draft(&self, request: Request<SetDraftRequest>) -> Result<Response<Draft>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        draft_ids(&r.node_id, &r.session_id)?;
        self.type_draft(&client, &r.node_id, &r.session_id, &r.text).await.map(Response::new)
    }

    async fn list_label_rules(
        &self,
        request: Request<ListLabelRulesRequest>,
    ) -> Result<Response<ListLabelRulesResponse>, Status> {
        self.rule_list(&self.client(&request)?, 0).await
    }

    async fn set_label_rule(
        &self,
        request: Request<SetLabelRuleRequest>,
    ) -> Result<Response<ListLabelRulesResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let labels = r.labels.into_iter().collect();
        let rule = Rule { id: r.id, cwd: r.cwd_prefix, labels, ..Default::default() };
        if !rule.is_simple() {
            return Err(Status::invalid_argument(
                "the directory of a rule is a whole path; `saarthi rule` takes one from ~",
            ));
        }
        let filed = self.set_rule(&client, rule, false).await?;
        self.rule_list(&client, filed.filed).await
    }

    async fn delete_label_rule(
        &self,
        request: Request<DeleteLabelRuleRequest>,
    ) -> Result<Response<ListLabelRulesResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        // Another of this id it was not told of.
        if !self.rules(&client).await?.iter().any(|rule| rule.id == r.id && rule.is_simple()) {
            return Err(Status::not_found(format!("no label rule {}", r.id)));
        }
        self.take_rule(&client, "", &r.id, false).await?;
        self.rule_list(&client, 0).await
    }

    async fn stats(&self, request: Request<StatsRequest>) -> Result<Response<StatsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let Some(by) = crate::stats::GroupBy::parse(&r.group_by) else {
            return Err(Status::invalid_argument("group by label:<key>, node, account, model, directory or launcher"));
        };
        let scope = crate::stats::Scope {
            since_ms: r.since_ms,
            until_ms: if r.until_ms > 0 { r.until_ms } else { i64::MAX },
            filter: Filter { node: r.node_id, session: r.session_id, ..filter(String::new(), r.labels)? },
        };
        if !scope.filter.session.is_empty() && scope.filter.node.is_empty() {
            return Err(Status::invalid_argument("a session is named with its node"));
        }
        let all = self.stats_of(&client, &scope, &by).await?;
        Ok(Response::new(StatsResponse {
            groups: all.groups.into_iter().map(group).collect(),
            total: all.total.map(group),
            group_by: by.name(),
        }))
    }

    async fn search(&self, request: Request<SearchRequest>) -> Result<Response<SearchResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let limit = if r.limit > 0 { r.limit.min(100) } else { 30 } as usize;
        let filter = Filter { node: r.node_id, ..filter(r.launched_by, r.labels)? };
        let hits = self
            .db
            .search(&r.query, limit, now_ms(), |s| filter.matches(s) && self.sees(&client, s))
            .await
            .map_err(internal)?;
        Ok(Response::new(SearchResponse {
            hits: hits
                .into_iter()
                .map(|h| SearchHit { session: Some(h.session), snippet: h.snippet, seq: h.seq })
                .collect(),
        }))
    }

    async fn history(&self, request: Request<HistoryRequest>) -> Result<Response<HistoryResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let mut before = if r.before_ms > 0 { r.before_ms } else { i64::MAX };
        let limit = if r.limit > 0 { r.limit.min(200) } else { 50 } as usize;
        let db = &self.db;
        let mut sessions = Vec::new();
        let filter = Filter { node: r.node_id, ..filter(r.launched_by, r.labels)? };
        // What the caller may not see takes no place in the page.
        while sessions.len() < limit {
            let found = db.history(before, limit as i64, &filter).await.map_err(internal)?;
            let over = found.len() < limit;
            before = found.last().map_or(before, |(s, ..)| s.started_ms);
            for (session, first_prompt, spent) in found {
                if sessions.len() < limit && self.sees(&client, &session) {
                    sessions.push(SessionHistory { session: Some(session), first_prompt, spent });
                }
            }
            if over {
                break;
            }
        }
        Ok(Response::new(HistoryResponse { sessions }))
    }

    async fn set_keep_awake(&self, request: Request<SetKeepAwakeRequest>) -> Result<Response<CommandResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.keep_awake(&client, &r.node_id, r.on).await.map(response)
    }

    async fn list_claude_tokens(
        &self,
        request: Request<ListClaudeTokensRequest>,
    ) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let client = self.client(&request)?;
        self.token_list(&client).await
    }

    async fn set_claude_token_expiry(
        &self,
        request: Request<SetClaudeTokenExpiryRequest>,
    ) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.set_account(&client, &r.name, Some((r.expires_ms > 0).then_some(r.expires_ms)), None).await?;
        self.token_list(&client).await
    }

    async fn set_claude_token_model(
        &self,
        request: Request<SetClaudeTokenModelRequest>,
    ) -> Result<Response<ListClaudeTokensResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.set_account(&client, &r.name, None, Some(&r.model)).await?;
        self.token_list(&client).await
    }

    async fn list_models(&self, request: Request<ListModelsRequest>) -> Result<Response<ListModelsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let (claude_token, models) = self.models_of(&client, r.claude_token).await?;
        Ok(Response::new(ListModelsResponse { claude_token, models }))
    }

    async fn set_default_claude_token(
        &self,
        request: Request<SetDefaultClaudeTokenRequest>,
    ) -> Result<Response<SetDefaultClaudeTokenResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.set_usual_account(&client, &r.node_id, "", &r.name).await?;
        Ok(Response::new(SetDefaultClaudeTokenResponse {}))
    }

    async fn register_push(
        &self,
        request: Request<RegisterPushRequest>,
    ) -> Result<Response<RegisterPushResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        self.push_to(&client, &r.endpoint, r.unregister).await?;
        Ok(Response::new(RegisterPushResponse {}))
    }

    type TerminalStream = Stream_<TerminalOut>;

    async fn terminal(
        &self,
        request: Request<tonic::Streaming<TerminalUp>>,
    ) -> Result<Response<Self::TerminalStream>, Status> {
        let client = self.client(&request)?;
        let mut inbound = request.into_inner();
        let first = inbound.message().await?.ok_or_else(|| Status::invalid_argument("an empty stream"))?;
        let early = first.r#in.clone().unwrap_or_default();
        let open = v2::terminal_up::Open { shell: first.shell_id, size: size(&early), ..Default::default() };
        let early = TerminalIn { input: early.input, ..Default::default() };
        let down = tokio_stream::iter([Ok(early)]).chain(inbound.map(|m| m.map(|m| m.r#in.unwrap_or_default())));
        // A message of v1 may hold both.
        let down = apart(down, |m| {
            let up = |body| Down::Terminal(v2::TerminalUp { body: Some(body) });
            let resize = size(&m).map(|s| up(v2::terminal_up::Body::Resize(s)));
            [resize, (!m.input.is_empty()).then(|| up(v2::terminal_up::Body::Input(m.input)))]
        });
        let up = crate::tunnel::open(self, &client, &first.node_id, What::Terminal(open), down).await?;
        Ok(Response::new(Box::pin(up.filter_map(|m| {
            use v2::terminal_down::Body::*;
            let out = match m {
                Ok(Up::Terminal(m)) => match m.body? {
                    Attached(shell_id) => TerminalOut { shell_id, ..Default::default() },
                    Output(output) => TerminalOut { output, ..Default::default() },
                    Ended(ended) => TerminalOut { ended, ..Default::default() },
                },
                Ok(Up::Failed(ended)) => TerminalOut { ended, ..Default::default() },
                Ok(_) => return None,
                Err(e) => return Some(Err(e)),
            };
            Some(Ok(out))
        }))))
    }

    type ExecStream = Stream_<ExecOut>;

    async fn exec(&self, request: Request<tonic::Streaming<ExecUp>>) -> Result<Response<Self::ExecStream>, Status> {
        let client = self.client(&request)?;
        let mut inbound = request.into_inner();
        let first = inbound.message().await?.ok_or_else(|| Status::invalid_argument("an empty stream"))?;
        let early = first.r#in.unwrap_or_default();
        let down = tokio_stream::iter([Ok(early)]).chain(inbound.map(|m| m.map(|m| m.r#in.unwrap_or_default())));
        let down = apart(down, |m| {
            let up = |body| Down::Exec(v2::ExecUp { body: Some(body) });
            let stdin = (!m.stdin.is_empty()).then(|| up(v2::exec_up::Body::Stdin(m.stdin)));
            [stdin, m.eof.then(|| up(v2::exec_up::Body::Eof(Default::default())))]
        });
        let what = What::Exec(v2::exec_up::Open { command: first.command, ..Default::default() });
        let up = crate::tunnel::open(self, &client, &first.node_id, what, down).await?;
        Ok(Response::new(Box::pin(up.filter_map(|m| {
            use v2::exec_down::Body::*;
            let out = match m {
                Ok(Up::Exec(m)) => match m.body? {
                    Stdout(stdout) => ExecOut { stdout, ..Default::default() },
                    Stderr(stderr) => ExecOut { stderr, ..Default::default() },
                    Exited(code) => ExecOut { exited: true, code, ..Default::default() },
                },
                Ok(Up::Failed(error)) => ExecOut { exited: true, code: 255, error, ..Default::default() },
                Ok(_) => return None,
                Err(e) => return Some(Err(e)),
            };
            Some(Ok(out))
        }))))
    }

    type ServiceRequestStream = Stream_<ServiceResponsePart>;

    async fn service_request(
        &self,
        request: Request<tonic::Streaming<ServiceRequestPart>>,
    ) -> Result<Response<Self::ServiceRequestStream>, Status> {
        let client = self.client(&request)?;
        let mut inbound = request.into_inner();
        let first = inbound.message().await?.ok_or_else(|| Status::invalid_argument("an empty request"))?;
        let head = first.head.ok_or_else(|| Status::invalid_argument("the first message carries the request head"))?;
        let headers = head.headers.into_iter().map(|h| v2::HttpHeader { name: h.name, value: h.value }).collect();
        let what = What::Service(v2::service_up::Open {
            node: String::new(),
            service: head.service,
            method: head.method,
            path: head.path,
            headers,
            has_body: head.has_body,
        });
        let down = tokio_stream::iter([Ok(first.body)])
            .chain(inbound.map(|m| m.map(|m| m.body)))
            .map(|m| m.map(|b| Down::Service(v2::ServiceUp { body: Some(v2::service_up::Body::BodyPiece(b)) })));
        let up = crate::tunnel::open(self, &client, &first.node_id, what, down).await?;
        Ok(Response::new(Box::pin(up.filter_map(|m| {
            use v2::service_down::Body::*;
            let part = match m {
                Ok(Up::Service(m)) => match m.body? {
                    Head(h) => {
                        let headers = h.headers.into_iter().map(|h| HttpHeader { name: h.name, value: h.value });
                        let head = HttpStatus { status: h.status, headers: headers.collect() };
                        ServiceResponsePart { head: Some(head), body: Vec::new() }
                    }
                    BodyPiece(body) => ServiceResponsePart { head: None, body },
                },
                Ok(Up::Failed(why)) => return Some(Err(Status::unavailable(why))),
                Ok(_) => return None,
                Err(e) => return Some(Err(e)),
            };
            Some(Ok(part))
        }))))
    }

    async fn list_refusals(
        &self,
        request: Request<ListRefusalsRequest>,
    ) -> Result<Response<ListRefusalsResponse>, Status> {
        let client = self.client(&request)?;
        let r = request.into_inner();
        let refusals = self.refusals(&client, r.before_id, r.limit).await?;
        let refusals = refusals
            .into_iter()
            .map(|(id, r)| Refusal {
                id,
                time_ms: r.time_ms,
                principal: r.principal,
                action: r.action,
                resource: r.resource,
                reason: r.reason,
            })
            .collect();
        Ok(Response::new(ListRefusalsResponse { refusals }))
    }

    async fn enrol_admin(&self, request: Request<EnrolAdminRequest>) -> Result<Response<EnrolAdminResponse>, Status> {
        let client = self.client(&request)?;
        let (link, expires_ms) = self.invite(&client, &request.into_inner().person).await?;
        Ok(Response::new(EnrolAdminResponse { link, expires_ms }))
    }

    async fn list_policies(
        &self,
        request: Request<ListPoliciesRequest>,
    ) -> Result<Response<ListPoliciesResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ManagePolicies", Res::Hub, json!({}))?;
        self.policy_list().await
    }

    async fn set_policy(&self, request: Request<SetPolicyRequest>) -> Result<Response<ListPoliciesResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ManagePolicies", Res::Hub, json!({}))?;
        let r = request.into_inner();
        self.store_policy(&r.id, &r.text, &client.to_string()).await?;
        self.policy_list().await
    }

    async fn delete_policy(
        &self,
        request: Request<DeletePolicyRequest>,
    ) -> Result<Response<ListPoliciesResponse>, Status> {
        let client = self.client(&request)?;
        self.authz.check(&client, "ManagePolicies", Res::Hub, json!({}))?;
        let r = request.into_inner();
        self.remove_policy(&r.id, &client.to_string()).await?;
        self.policy_list().await
    }
}
