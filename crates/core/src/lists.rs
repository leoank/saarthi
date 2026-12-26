//! What the clients' session lists share (phase PHS-20261209-gmam6v item 6), moved from the
//! app's `Filter.kt`, `History.kt`, `Pending.kt` and `Ui.kt`: the sessions filter and who
//! launched a session, the repository a session works in, the history grouped by day, and a
//! request's questions, one-line summary and an answer typed in the prompt box.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::{HistoryItem, PendingInfo, Question, SessionInfo};

/// The `launcher` that means the client itself, whose own launcher name the hub says later.
pub const YOU: &str = "you";

/// How many sessions a page of history asks the hub for.
pub const HISTORY_PAGE: u32 = 50;

/// Which sessions a list shows (phase PHS-20261126-f3e51h item 6): one machine, one
/// repository (the live list only: the hub pages history and knows no repositories), who
/// launched them, and labels their launcher set. Empty fields keep everything.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SessionsFilter {
    #[uniffi(default = "")]
    pub node_id: String,
    #[uniffi(default = "")]
    pub repo: String,
    /// [`YOU`] for this client, `node:` for every session started at a machine, `client:` for
    /// every one a client or app started, or one launcher exactly (`client:ctl`).
    #[uniffi(default = "")]
    pub launcher: String,
    #[uniffi(default)]
    pub labels: HashMap<String, String>,
}

/// How many parts of the filter are set; history leaves the repository out.
#[uniffi::export]
pub fn filter_count(filter: &SessionsFilter, with_repo: bool) -> u32 {
    [filter.node_id.as_str(), if with_repo { filter.repo.as_str() } else { "" }, filter.launcher.as_str()]
        .iter()
        .filter(|p| !p.is_empty())
        .count() as u32
        + filter.labels.len() as u32
}

/// The launcher the filter asks the hub for: the client's own name for [`YOU`] (`you` as the
/// hub said it), else as set.
#[uniffi::export]
pub fn filter_launcher(filter: &SessionsFilter, you: String) -> String {
    if filter.launcher == YOU { you } else { filter.launcher.clone() }
}

/// Whether the filter keeps a session.
#[uniffi::export]
pub fn filter_matches(filter: &SessionsFilter, session: &SessionInfo, you: String, with_repo: bool) -> bool {
    if !filter.node_id.is_empty() && session.node_id != filter.node_id {
        return false;
    }
    if with_repo && !filter.repo.is_empty() && session_repo(&session.cwd, &session.git_branch) != filter.repo {
        return false;
    }
    if !filter.launcher.is_empty() && !launched_by(&session.launched_by, &filter_launcher(filter, you)) {
        return false;
    }
    filter.labels.iter().all(|(k, v)| session.labels.get(k) == Some(v))
}

/// The filter as the app keeps it in its preferences.
#[uniffi::export]
pub fn filter_to_json(filter: &SessionsFilter) -> String {
    json!({"node": filter.node_id, "repo": filter.repo, "launcher": filter.launcher, "labels": filter.labels})
        .to_string()
}

#[uniffi::export]
pub fn filter_from_json(text: &str) -> Option<SessionsFilter> {
    let v: Value = serde_json::from_str(text).ok()?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    Some(SessionsFilter {
        node_id: s("node"),
        repo: s("repo"),
        launcher: s("launcher"),
        labels: v["labels"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect(),
    })
}

/// The app's older scope before the filter: `node:<id>` or `repo:<name>`.
#[uniffi::export]
pub fn filter_from_scope(scope: &str) -> SessionsFilter {
    SessionsFilter {
        node_id: scope.strip_prefix("node:").unwrap_or_default().to_string(),
        repo: scope.strip_prefix("repo:").unwrap_or_default().to_string(),
        ..Default::default()
    }
}

/// The filter's parts as short phrases under a list's title: `ghost001`, `app`, `by you`,
/// `job=1234`; `node_name` is the machine's name (or what to say of a gone one).
#[uniffi::export]
pub fn filter_phrases(filter: &SessionsFilter, node_name: String, you: String, with_repo: bool) -> Vec<String> {
    let mut out = Vec::new();
    if !filter.node_id.is_empty() {
        out.push(node_name);
    }
    if with_repo && !filter.repo.is_empty() {
        out.push(filter.repo.clone());
    }
    match filter.launcher.as_str() {
        "" => {}
        YOU => out.push("by you".into()),
        "node:" => out.push("by hand".into()),
        "client:" => out.push("by clients".into()),
        l => out.push(format!("by {}", launcher_label(l, &you))),
    }
    let mut labels: Vec<_> = filter.labels.iter().map(|(k, v)| format!("{k}={v}")).collect();
    labels.sort();
    out.extend(labels);
    out
}

/// Whether a session launched by `launcher` is one `by` names: exactly, or every launcher of
/// a kind when `by` ends in `:`, as the hub matches them. An empty `by` (this client, before
/// the hub has said its name) matches nothing.
#[uniffi::export]
pub fn launched_by(launcher: &str, by: &str) -> bool {
    !by.is_empty() && if by.ends_with(':') { launcher.starts_with(by) } else { launcher == by }
}

/// A launcher in a few characters, for a row and the filter: `you`, `ctl`, `at machine`.
#[uniffi::export]
pub fn launcher_label(launcher: &str, you: &str) -> String {
    if launcher.is_empty() {
        String::new()
    } else if launcher == you {
        "you".into()
    } else if let Some(machine) = launcher.strip_prefix("node:") {
        format!("at {machine}")
    } else {
        launcher.split_once(':').map_or(launcher, |(_, name)| name).to_string()
    }
}

/// Whether a session is at work: Claude on a turn, or shells it started still running in the
/// background (as Claude Code keeps it busy with them); listed with the working ones.
#[uniffi::export]
pub fn session_working(session: &SessionInfo) -> bool {
    session.ended_ms.is_none()
        && (session.busy || !session.agents.is_empty() || session.background_tasks.iter().any(|t| t.running()))
}

/// The repository a session works in, by its folder's name: a worktree's folder is often
/// named after its branch (or is `main`), and then the repository is the folder above.
#[uniffi::export]
pub fn session_repo(cwd: &str, git_branch: &str) -> String {
    let parts: Vec<&str> = cwd.split('/').filter(|p| !p.is_empty()).collect();
    let folder = parts.last().copied().unwrap_or_default();
    let last = git_branch.rsplit('/').next().unwrap_or_default();
    let branchy = !git_branch.trim().is_empty() && (folder == git_branch || folder == last);
    if (branchy || folder == "main" || folder == "master") && parts.len() >= 2 {
        parts[parts.len() - 2].to_string()
    } else {
        folder.to_string()
    }
}

/// A page of history: the sessions under one day, each with the copies that continue it
/// (resumed or forked) when those are loaded too.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryDay {
    /// `Today`, `Yesterday`, else `Monday 7 December`.
    pub label: String,
    /// The day as `2026-12-07`, a key for a list.
    pub date: String,
    pub groups: Vec<HistoryGroup>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryGroup {
    pub item: HistoryItem,
    /// Its copies and theirs, oldest first.
    pub continued: Vec<HistoryItem>,
}

const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn local_date(ms: i64, offset_s: i32) -> jiff::civil::Date {
    let offset = jiff::tz::Offset::from_seconds(offset_s).unwrap_or(jiff::tz::Offset::UTC);
    jiff::Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned(offset.to_time_zone()).date()
}

/// The day a time falls on where the client is (`offset_s` east of UTC): `Today`, `Yesterday`,
/// else `Monday 7 December`.
#[uniffi::export]
pub fn day_label(ms: i64, now_ms: i64, offset_s: i32) -> String {
    label(local_date(ms, offset_s), local_date(now_ms, offset_s))
}

fn label(d: jiff::civil::Date, today: jiff::civil::Date) -> String {
    if d == today {
        "Today".to_string()
    } else if today.yesterday().ok() == Some(d) {
        "Yesterday".to_string()
    } else {
        let weekday = WEEKDAYS[d.weekday().to_monday_zero_offset() as usize];
        format!("{weekday} {} {}", d.day(), MONTHS[d.month() as usize - 1])
    }
}

/// The history as loaded, newest first, by the day each session started where the client is
/// (`offset_s` east of UTC), a continuing copy under the session it continues (phase
/// PHS-20261117-f22kxe item 15).
#[uniffi::export]
pub fn history_days(items: Vec<HistoryItem>, now_ms: i64, offset_s: i32) -> Vec<HistoryDay> {
    let key = |s: &SessionInfo, id: &str| format!("{}/{id}", s.node_id);
    let loaded: std::collections::HashSet<String> = items.iter().map(|h| key(&h.session, &h.session.id)).collect();
    let nested =
        |h: &HistoryItem| !h.session.parent_id.is_empty() && loaded.contains(&key(&h.session, &h.session.parent_id));
    let mut children: HashMap<String, Vec<&HistoryItem>> = HashMap::new();
    for h in items.iter().filter(|h| nested(h)) {
        children.entry(key(&h.session, &h.session.parent_id)).or_default().push(h);
    }
    fn descendants(
        h: &HistoryItem,
        children: &HashMap<String, Vec<&HistoryItem>>,
        seen: &mut std::collections::HashSet<String>,
    ) -> Vec<HistoryItem> {
        let mut out = Vec::new();
        let mut direct: Vec<&HistoryItem> =
            children.get(&format!("{}/{}", h.session.node_id, h.session.id)).cloned().unwrap_or_default();
        direct.sort_by_key(|c| c.session.started_ms);
        for c in direct {
            if seen.insert(format!("{}/{}", c.session.node_id, c.session.id)) {
                out.push(c.clone());
                out.extend(descendants(c, children, seen));
            }
        }
        out
    }
    let today = local_date(now_ms, offset_s);
    let mut days: Vec<HistoryDay> = Vec::new();
    for h in items.iter().filter(|h| !nested(h)) {
        let d = local_date(h.session.started_ms, offset_s);
        let date = d.to_string();
        if days.last().is_none_or(|day| day.date != date) {
            days.push(HistoryDay { label: label(d, today), date, groups: Vec::new() });
        }
        let continued = descendants(h, &children, &mut std::collections::HashSet::new());
        days.last_mut().unwrap().groups.push(HistoryGroup { item: h.clone(), continued });
    }
    days
}

/// Where the next page of history starts: before the last session loaded; 0 for the first.
#[uniffi::export]
pub fn history_before(items: &[HistoryItem], more: bool) -> i64 {
    if more { items.last().map_or(0, |h| h.session.started_ms) } else { 0 }
}

/// Whether a page that came back holds a full page, so an older one may follow.
#[uniffi::export]
pub fn history_has_more(page_len: u32) -> bool {
    page_len == HISTORY_PAGE
}

#[uniffi::export]
pub fn history_page() -> u32 {
    HISTORY_PAGE
}

/// The questions of an AskUserQuestion input, `{"questions": [{"question", "header",
/// "multiSelect", "options": [{"label", "description"}]}]}`.
#[uniffi::export]
pub fn questions_of(input_json: &str) -> Vec<Question> {
    let input: Value = serde_json::from_str(input_json).unwrap_or_default();
    questions(&input)
}

pub(crate) fn questions(input: &Value) -> Vec<Question> {
    input["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|q| {
            let options: Vec<&Value> =
                q["options"].as_array().into_iter().flatten().filter(|o| o["label"].is_string()).collect();
            Question {
                question: q["question"].as_str().unwrap_or_default().into(),
                header: q["header"].as_str().unwrap_or_default().into(),
                multi_select: q["multiSelect"].as_bool().unwrap_or(false),
                options: options.iter().map(|o| o["label"].as_str().unwrap_or_default().to_string()).collect(),
                descriptions: options
                    .iter()
                    .map(|o| o["description"].as_str().unwrap_or_default().to_string())
                    .collect(),
            }
        })
        .collect()
}

/// A request in one line, for a list: `Bash  git push`, `Question  Which one?`. Of one with more lines it says how many
/// before anything else, as it may be allowed from there: `Bash, 3 lines  git status`.
pub fn pending_line(tool_name: &str, input_json: &str) -> String {
    let input: Value = serde_json::from_str(input_json).unwrap_or_default();
    let name = if input["questions"].is_array() { "Question" } else { tool_name };
    let what = crate::conversation::key_input(&input).unwrap_or_else(|| input_json.to_string());
    let more = match what.trim_end().lines().count() {
        0 | 1 => String::new(),
        n => format!(", {n} lines"),
    };
    format!("{name}{more}  {}", what.lines().next().unwrap_or_default())
}

/// All that a call is made with, for whoever is asked to allow it: what it is about, and every other input under it by its
/// name.
pub fn pending_whole(tool_name: &str, input_json: &str) -> String {
    let input: Value = serde_json::from_str(input_json).unwrap_or_default();
    let Some(about) = crate::conversation::key_input(&input) else { return format!("{tool_name}  {input_json}") };
    let mut whole = format!("{tool_name}  {}", about.trim_end());
    let mut said = false;
    for (name, value) in input.as_object().into_iter().flatten() {
        if !said && value.as_str() == Some(&about) {
            said = true;
            continue;
        }
        let value = value.as_str().map_or_else(|| value.to_string(), |v| v.trim_end().to_string());
        whole += &format!("\n{name}: {value}");
    }
    whole
}

/// An option chosen by its number, as typed in the prompt box: the single question of `p`
/// answered with option `text`, or in the person's own words when `text` is not the number
/// of one. None when `p` is not one question with a single answer.
#[uniffi::export]
pub fn typed_answer(p: &PendingInfo, text: &str) -> Option<HashMap<String, Vec<String>>> {
    let [q] = p.questions.as_slice() else { return None };
    if q.multi_select {
        return None;
    }
    let text = text.trim();
    let option =
        text.trim_end_matches('.').parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|i| q.options.get(i));
    Some(HashMap::from([(q.question.clone(), vec![option.cloned().unwrap_or_else(|| text.to_string())])]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(node: &str, id: &str, started_ms: i64) -> SessionInfo {
        SessionInfo { node_id: node.into(), id: id.into(), started_ms, ..Default::default() }
    }

    fn item(s: SessionInfo) -> HistoryItem {
        HistoryItem { session: s, title: String::new(), input_tokens: 0, output_tokens: 0, cost_usd: 0.0, messages: 0 }
    }

    #[test]
    fn the_filter_keeps_a_machine_a_repository_a_launcher_and_labels_and_round_trips() {
        let mut s = session("n1", "s1", 0);
        s.cwd = "/home/a/work/saarthi/main".into();
        s.git_branch = "main".into();
        s.launched_by = "client:phone".into();
        s.labels.insert("job".into(), "12".into());
        let mut f =
            SessionsFilter { node_id: "n1".into(), repo: "saarthi".into(), launcher: YOU.into(), ..Default::default() };
        assert!(filter_matches(&f, &s, "client:phone".into(), true));
        assert!(!filter_matches(&f, &s, "".into(), true), "this client's name not known yet");
        f.launcher = "client:".into();
        f.labels.insert("job".into(), "12".into());
        assert!(filter_matches(&f, &s, String::new(), true));
        f.labels.insert("job".into(), "13".into());
        assert!(!filter_matches(&f, &s, String::new(), true));
        assert_eq!(filter_count(&f, true), 4);
        assert_eq!(filter_count(&f, false), 3);
        assert_eq!(filter_from_json(&filter_to_json(&f)), Some(f.clone()));
        assert_eq!(filter_from_scope("node:n2").node_id, "n2");
        assert_eq!(
            filter_phrases(&f, "ghost".into(), String::new(), true),
            ["ghost", "saarthi", "by clients", "job=13"]
        );
    }

    #[test]
    fn a_session_with_a_shell_running_is_at_work() {
        let mut s = session("n", "s", 0);
        assert!(!session_working(&s));
        let shell = |status: &str| crate::BackgroundTask {
            id: "b".into(),
            kind: "shell".into(),
            status: status.into(),
            description: String::new(),
            command: String::new(),
            started_ms: 0,
            ended_ms: 0,
        };
        s.background_tasks = vec![shell("completed")];
        assert!(!session_working(&s));
        s.background_tasks.push(shell("running"));
        assert!(session_working(&s));
        s.background_tasks.clear();
        s.agents = vec![Default::default()];
        assert!(session_working(&s), "its agents work");
        s.ended_ms = Some(1);
        assert!(!session_working(&s), "an ended one is not");
    }

    #[test]
    fn launchers_and_repositories_read_as_the_app_put_them() {
        assert_eq!(launcher_label("client:phone", "client:phone"), "you");
        assert_eq!(launcher_label("node:ghost", ""), "at ghost");
        assert_eq!(launcher_label("client:ctl", ""), "ctl");
        assert!(launched_by("node:ghost", "node:") && !launched_by("x", ""));
        assert_eq!(session_repo("/w/saarthi/feat-x", "ank/feat-x"), "saarthi");
        assert_eq!(session_repo("/w/saarthi", "main"), "saarthi");
        assert_eq!(session_repo("/w/saarthi/main", ""), "saarthi");
    }

    #[test]
    fn history_goes_by_day_where_the_client_is_with_a_copy_under_what_it_continues() {
        // 2026-12-09 10:00 UTC, and the day before; at UTC+1 for the client
        let now = 1_796_810_400_000;
        let day = 86_400_000;
        let mut copy = session("n", "c", now - 1000);
        copy.parent_id = "a".into();
        let items = vec![
            item(copy),
            item(session("n", "a", now - 2000)),
            item(session("n", "b", now - day)),
            item(session("n", "d", now - 3 * day)),
        ];
        let days = history_days(items.clone(), now, 3600);
        assert_eq!(
            days.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(),
            ["Today", "Yesterday", "Sunday 6 December"]
        );
        assert_eq!(days[0].groups.len(), 1);
        assert_eq!(days[0].groups[0].continued[0].session.id, "c");
        assert_eq!(history_before(&items, true), now - 3 * day);
        assert_eq!(history_before(&items, false), 0);
    }

    #[test]
    fn a_question_is_read_summed_up_and_answered_by_number_or_in_words() {
        let input = r#"{"questions":[{"question":"Which?","header":"Pick","options":[{"label":"A","description":"first"},{"label":"B"}]}]}"#;
        let qs = questions_of(input);
        assert_eq!(
            (qs[0].options.clone(), qs[0].descriptions.clone()),
            (vec!["A".to_string(), "B".into()], vec!["first".to_string(), String::new()])
        );
        assert_eq!(pending_line("AskUserQuestion", input), "Question  Which?");
        assert_eq!(pending_line("Bash", r#"{"command":"git push"}"#), "Bash  git push");
        assert_eq!(pending_line("Bash", r#"{"command":"git push\n\nmore\n"}"#), "Bash, 3 lines  git push");
        let p = PendingInfo {
            node_id: String::new(),
            id: String::new(),
            session_id: String::new(),
            tool_name: String::new(),
            tool_input_json: input.into(),
            questions: qs,
            summary: String::new(),
            created_ms: 0,
        };
        assert_eq!(typed_answer(&p, "2."), Some(HashMap::from([("Which?".to_string(), vec!["B".to_string()])])));
        assert_eq!(
            typed_answer(&p, "neither"),
            Some(HashMap::from([("Which?".to_string(), vec!["neither".to_string()])]))
        );
    }
}
