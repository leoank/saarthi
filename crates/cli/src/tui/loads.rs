//! What is fetched, most of it beside the event loop, and put into the state when it comes.

use std::sync::Arc;

use saarthi_core::projects::PROJECT;
use saarthi_core::{FolderInfo, Hub};
use tokio::sync::mpsc;

use super::CALL;
use super::actions::{Did, done};
use super::state::{Action, DraftKey, ModelsOf, Place, Projects, State};

/// What a load run in the background brought back, for the loop to apply: the history's
/// pages and searches, and the statistics, so the screen keeps answering keys while the hub
/// works (phase PHS-20261214-rk9bm8 item 9). `asked_gen` drops an answer overtaken by a newer
/// question.
pub(super) enum Loaded {
    /// Why the accounts could not be read; none when they were.
    Accounts(Option<String>),
    History {
        asked_gen: u64,
        more: bool,
        page: Result<saarthi_core::HistoryPage, String>,
    },
    /// How many sessions the history has for this filter and these words, and for each other choice.
    Counted {
        of: saarthi_core::lists::SessionsFilter,
        query: String,
        counts: saarthi_core::SessionCounts,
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
    /// The output of the shell under the sheet's cursor, for its detail pane (item 28).
    Sheet {
        key: (String, String, String),
        got: Result<(String, bool), String>,
    },
    /// What a folder would run, whether that is another than what was to be trusted; and with `gave` that it was trusted, or no more.
    Folder {
        at: Place,
        got: Box<Result<(FolderInfo, bool), String>>,
        gave: Option<bool>,
    },
    /// Which models there are.
    Models {
        of: ModelsOf,
        got: Result<saarthi_core::models::ModelList, String>,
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
    /// How another action went.
    Done {
        action: Action,
        got: Result<Did, String>,
    },
    /// A draft was saved, at this time of the hub's.
    Kept {
        key: DraftKey,
        got: Result<i64, String>,
    },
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
        Loaded::Counted { of, query, counts } if of == state.history.filter && query == state.history.query => {
            state.history.counts = Some(counts);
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
        Loaded::Accounts(why) => state.no_accounts = why,
        Loaded::Output { node, session, task, got } => state.output_arrived(node, session, task, got),
        Loaded::Sheet { key, got } => state.sheet_arrived(key, got),
        Loaded::Folder { at, got, gave } => state.folder_arrived(at, *got, gave),
        Loaded::Models { of, got } => state.models_arrived(of, got),
        Loaded::Projects(p) => state.projects = p,
        Loaded::Done { action, got } => done(state, action, got),
        Loaded::Kept { key, got } => {
            state.draft(&key).saved(got.as_ref().ok().copied(), saarthi_node::outbox::now_ms());
            if let Err(e) = got {
                state.say(format!("the draft was not kept: {e}"), true);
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

/// How many of the last sessions tell a folder's likely project.
const RECENT: u32 = 200;

/// The projects there are, and the last sessions, in the background. Without them the box offers what the
/// live sessions have.
pub(super) fn fetch_projects(hub: &Arc<Hub>, tx: &mpsc::UnboundedSender<Loaded>) {
    let (hub, tx) = (hub.clone(), tx.clone());
    tokio::spawn(async move {
        let known = hub.label_values(PROJECT.into()).await.unwrap_or_default().into_iter().map(|v| v.value).collect();
        let last = hub.history(String::new(), String::new(), RECENT, Default::default()).await;
        let recent = last.map(|page| page.items.into_iter().map(|h| h.session).collect()).unwrap_or_default();
        let _ = tx.send(Loaded::Projects(Projects { known, recent }));
    });
}

/// Which models there are, which a machine may ask its agent for.
pub(super) fn fetch_models(hub: &Arc<Hub>, of: ModelsOf, tx: &mpsc::UnboundedSender<Loaded>) {
    let (hub, tx) = (hub.clone(), tx.clone());
    tokio::spawn(async move {
        let asked = async {
            match of.clone() {
                ModelsOf::Start { node, harness, account } => hub.models_for_start(node, harness, account).await,
                ModelsOf::Session { id, harness } => hub.models_of_session(id, harness).await,
            }
        };
        let got = in_time(tokio::time::timeout(CALL, asked).await);
        let _ = tx.send(Loaded::Models { of, got });
    });
}

/// The end of what a background shell wrote, and whether more came before it.
pub(super) async fn output(hub: &Hub, session: &str, task: &str) -> Result<(String, bool), String> {
    let got = in_time(tokio::time::timeout(CALL, hub.task_output(session.into(), task.into())).await)?;
    Ok((got.output, got.truncated))
}

/// What a background shell wrote, fetched off the event loop (item 10): a slow node, or a
/// session that is slow to answer, never stops keys being read. Its answer opens over the
/// session, rather than as a line, if the person still waits for it.
pub(super) fn fetch_output(
    hub: &Arc<Hub>,
    state: &mut State,
    node: String,
    session: String,
    task: String,
    tx: &mpsc::UnboundedSender<Loaded>,
) {
    // The latest asked for wins: an earlier one still on its way is dropped when it comes
    // (pre-review T15). Following asks again only once the last has come (`due_output`).
    state.asked_output(&node, &session, &task);
    let (hub, tx) = (hub.clone(), tx.clone());
    tokio::spawn(async move {
        let got = output(&hub, &session, &task).await;
        let _ = tx.send(Loaded::Output { node, session, task, got });
    });
}
