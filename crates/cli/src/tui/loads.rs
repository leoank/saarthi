//! What is fetched, most of it beside the event loop, and put into the state when it comes.

use anyhow::Result;
use saarthi_core::projects::PROJECT;
use saarthi_proto::control::v1::*;
use tokio::sync::mpsc;

use super::CALL;
use super::state::{Action, DraftKey, Projects, State};
use crate::ctl::Client;

/// What a load run in the background brought back, for the loop to apply: the history's
/// pages and searches, and the statistics, so the screen keeps answering keys while the hub
/// works (phase PHS-20261214-rk9bm8 item 9). `asked_gen` drops an answer overtaken by a newer
/// question.
pub(super) enum Loaded {
    History {
        asked_gen: u64,
        more: bool,
        page: Result<Vec<saarthi_core::HistoryItem>, String>,
    },
    Search {
        asked_gen: u64,
        hits: Result<Vec<saarthi_core::SearchHit>, String>,
    },
    Stats {
        asked_gen: u64,
        data: Result<Box<saarthi_core::StatsInfo>, String>,
    },
    Output {
        node: String,
        session: String,
        task: String,
        got: Result<(String, bool), String>,
    },
    Reloaded(Box<Result<Snapshot, String>>),
    /// The output of the shell under the sheet's cursor, for its detail pane (item 28).
    Sheet {
        key: (String, String, String),
        got: Result<(String, bool), String>,
    },
    /// What picking a project goes by.
    Projects(Projects),
    /// How a prompt, a start, a resume or a fork went: what to tell the person; and the session a resume went on as,
    /// when that is another.
    Went {
        action: Action,
        got: Result<String, String>,
        went_on_as: Option<(String, String)>,
    },
    /// A draft was saved, at this time of the hub's.
    Kept {
        key: DraftKey,
        got: Result<i64, String>,
    },
    /// Each account's models, for the pickers (ADR-0093); an account the hub could not list
    /// is left out.
    Models(std::collections::BTreeMap<String, Vec<saarthi_core::models::ModelInfo>>),
}

/// Applies a background load's answer, unless a newer question overtook it.
pub(super) fn apply_loaded(state: &mut State, l: Loaded) {
    match l {
        Loaded::History { asked_gen, more, page } if asked_gen == state.history.asked_gen => match page {
            Ok(page) => state.history_page(page, more),
            Err(e) => {
                state.history.loading = false;
                state.history.error = Some(e);
            }
        },
        Loaded::Search { asked_gen, hits } if asked_gen == state.history.asked_gen => {
            state.history.loading = false;
            match hits {
                Ok(hits) => state.history.hits = hits,
                Err(e) => state.say(e, true),
            }
        }
        Loaded::Stats { asked_gen, data } if asked_gen == state.stats.asked_gen => {
            let st = &mut state.stats;
            st.loading = false;
            match data {
                Ok(d) => {
                    st.error = None;
                    st.data = Some(*d);
                }
                Err(e) => st.error = Some(e),
            }
        }
        Loaded::Output { node, session, task, got } => state.output_arrived(node, session, task, got),
        Loaded::Sheet { key, got } => state.sheet_arrived(key, got),
        Loaded::Models(m) if !m.is_empty() => state.models = m,
        Loaded::Projects(p) => state.projects = p,
        Loaded::Kept { key, got } => {
            state.draft(&key).saved(got.as_ref().ok().copied(), saarthi_node::outbox::now_ms());
            if let Err(e) = got {
                state.say(format!("the draft was not kept: {e}"), true);
            }
        }
        Loaded::Reloaded(got) => {
            state.reloading_since = None;
            let ok = got.is_ok();
            apply_all(state, *got);
            if ok {
                state.say("reloaded", false);
            }
        }
        _ => {}
    }
}

/// A call's outcome as the loop shows it, in time or not.
pub(super) fn in_time<T, E: std::fmt::Display>(
    r: Result<Result<T, E>, tokio::time::error::Elapsed>,
) -> Result<T, String> {
    match r {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("the hub did not answer in time".into()),
    }
}

/// How often the pickers' model lists are asked for again; the hub keeps each an hour.
pub(super) const MODELS_EVERY_MS: i64 = 600_000;

/// Each account's models (ADR-0093), in the background: the accounts the hub showed, else the
/// first it lets this client see.
pub(super) fn fetch_models(c: &Client, state: &State, tx: &mpsc::UnboundedSender<Loaded>) {
    let mut names: Vec<String> = state.tokens.iter().map(|t| t.name.clone()).collect();
    if names.is_empty() {
        names.push(String::new());
    }
    let (mut c, tx) = (c.clone(), tx.clone());
    tokio::spawn(async move {
        let mut got = std::collections::BTreeMap::new();
        for name in names {
            let req = ListModelsRequest { claude_token: name };
            if let Ok(Ok(r)) = tokio::time::timeout(CALL, c.list_models(req)).await {
                let r = r.into_inner();
                got.insert(r.claude_token, r.models.into_iter().map(Into::into).collect());
            }
        }
        let _ = tx.send(Loaded::Models(got));
    });
}

/// How many of the last sessions tell a folder's likely project.
const RECENT: u32 = 200;

/// The projects there are, and the last sessions, in the background. Without them the box offers what the
/// live sessions have.
pub(super) fn fetch_projects(c: &Client, tx: &mpsc::UnboundedSender<Loaded>) {
    let (mut c, tx) = (c.clone(), tx.clone());
    tokio::spawn(async move {
        let mut got = Projects::default();
        let all = StatsRequest { group_by: format!("label:{PROJECT}"), ..Default::default() };
        if let Ok(Ok(r)) = tokio::time::timeout(CALL, c.stats(all)).await {
            got.known = r.into_inner().groups.into_iter().map(|g| g.key).filter(|k| !k.is_empty()).collect();
        }
        let last = HistoryRequest { limit: RECENT, ..Default::default() };
        if let Ok(Ok(r)) = tokio::time::timeout(CALL, c.history(last)).await {
            let sessions = r.into_inner().sessions.into_iter().filter_map(|h| h.session);
            got.recent = sessions.map(saarthi_core::session_info).collect();
        }
        let _ = tx.send(Loaded::Projects(got));
    });
}

pub(super) async fn tokens(c: &mut Client) -> Result<Vec<ClaudeToken>> {
    Ok(c.list_claude_tokens(ListClaudeTokensRequest {}).await?.into_inner().tokens)
}

/// Everything the dashboard shows, as the hub has it now.
pub(super) struct Snapshot {
    nodes: Vec<Node>,
    sessions: Vec<saarthi_proto::event::v1::Session>,
    pending: Vec<(String, saarthi_proto::event::v1::PendingRequest)>,
    you: String,
    accounts: Vec<ClaudeToken>,
    /// This person's new-session draft, and the hub's time of the last word of it when it was asked for.
    draft: Option<(saarthi_proto::control::v1::Draft, i64)>,
}

async fn fetch_all(c: &mut Client, drafted: i64) -> Result<Snapshot, String> {
    let all = async {
        let listed = c.list_nodes(ListNodesRequest {}).await?.into_inner();
        let (nodes, you) = (listed.nodes, listed.you);
        let sessions = c
            .list_sessions(ListSessionsRequest { node_id: String::new(), include_ended: false, ..Default::default() })
            .await?
            .into_inner()
            .sessions;
        let pending = c
            .list_pending(ListPendingRequest {})
            .await?
            .into_inner()
            .pending
            .into_iter()
            .filter_map(|p| Some((p.node_id, p.request?)))
            .collect();
        anyhow::Ok((nodes, sessions, pending, you))
    };
    match tokio::time::timeout(CALL, all).await {
        Ok(Ok((nodes, sessions, pending, you))) => {
            // A hub without accounts answers with none; an older one may not answer.
            let accounts = tokens(c).await.unwrap_or_default();
            let draft = c.get_draft(GetDraftRequest::default()).await.ok().map(|d| (d.into_inner(), drafted));
            Ok(Snapshot { nodes, sessions, pending, you, accounts, draft })
        }
        Ok(Err(e)) => Err(format!("{e:#}")),
        Err(_) => Err("the hub did not answer".into()),
    }
}

fn apply_all(state: &mut State, got: Result<Snapshot, String>) {
    match got {
        Ok(snap) => {
            state.you = snap.you;
            state.load(snap.nodes, snap.sessions, snap.pending, snap.accounts);
            if let Some((d, asked)) = snap.draft {
                state.apply_draft(d, Some(asked));
            }
        }
        Err(e) => state.say(e, true),
    }
}

/// Everything at once: after connecting and after a reconnect.
pub(super) async fn reload(c: &mut Client, state: &mut State) {
    let drafted = state.draft(&DraftKey::default()).at();
    let got = fetch_all(c, drafted).await;
    apply_all(state, got);
}

/// Everything again on `r`, in the background, the status line turning while it comes.
pub(super) fn reload_in_background(c: &Client, state: &mut State, tx: &mpsc::UnboundedSender<Loaded>) {
    if state.reloading_since.is_some() {
        return;
    }
    state.reloading_since = Some(saarthi_node::outbox::now_ms());
    let drafted = state.draft(&DraftKey::default()).at();
    let mut c = c.clone();
    let tx = tx.clone();
    tokio::spawn(async move {
        let got = fetch_all(&mut c, drafted).await;
        let _ = tx.send(Loaded::Reloaded(Box::new(got)));
    });
}

/// What a background shell wrote, fetched off the event loop (item 10): a slow node, or a
/// session that is slow to answer, never stops keys being read. Its answer opens over the
/// session, rather than as a line, if the person still waits for it.
pub(super) fn fetch_output(
    c: &Client,
    state: &mut State,
    node: String,
    session: String,
    task: String,
    tx: &mpsc::UnboundedSender<Loaded>,
) {
    // The latest asked for wins: an earlier one still on its way is dropped when it comes
    // (pre-review T15). Following asks again only once the last has come (`due_output`).
    state.asked_output(&node, &session, &task);
    let mut c = c.clone();
    let tx = tx.clone();
    tokio::spawn(async move {
        let req = TaskOutputRequest { node_id: node.clone(), session_id: session.clone(), task_id: task.clone() };
        let got = match tokio::time::timeout(CALL, c.task_output(req)).await {
            Ok(Ok(r)) => {
                let r = r.into_inner();
                Ok((r.output, r.truncated))
            }
            Ok(Err(e)) => Err(e.message().to_string()),
            Err(_) => Err("the hub did not answer in time".to_string()),
        };
        let _ = tx.send(Loaded::Output { node, session, task, got });
    });
}
