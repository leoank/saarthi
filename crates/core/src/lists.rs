//! What the clients' session lists share (phase PHS-20261209-gmam6v item 6), moved from the
//! app's `Filter.kt`, `History.kt`, `Pending.kt` and `Ui.kt`: the sessions filter and who
//! launched a session, the repository a session works in, the history grouped by day, and a
//! request's questions, one-line summary and an answer typed in the prompt box.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::{AskedKind, HistoryItem, LabelValue, PendingInfo, Question, SessionInfo};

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
    if with_repo && !filter.repo.is_empty() && !in_repo(session, &filter.repo) {
        return false;
    }
    // What a session of one's own started is of one's own doing too: it may be what asks.
    let by = filter_launcher(filter, you);
    if !filter.launcher.is_empty()
        && !launched_by(&session.launched_by, &by)
        && !launched_by(&session.launched_first, &by)
    {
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
        "session:" => out.push("by a session".into()),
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

/// How many sessions of `launchers` are of one that `by` names: exactly, or every launcher of a kind.
#[uniffi::export]
pub fn counted_by(launchers: &[LabelValue], by: &str) -> u32 {
    launchers.iter().filter(|l| launched_by(&l.value, by)).map(|l| l.sessions).sum()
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
    } else if launcher.starts_with("session:") {
        "another session".into()
    } else if let Some(app) = launcher.strip_prefix("app:") {
        // Its id ends in digits that tell two of one name apart, for a policy.
        app.rsplit_once('.').map_or(app, |(name, _)| name).into()
    } else {
        launcher.split_once(':').map_or(launcher, |(_, name)| name).to_string()
    }
}

/// By whom a session was begun, where that is no person: `from Prepare release 2.4`, `by notes`; empty for any other.
/// `title` is what the one that started it is called.
#[uniffi::export]
pub fn begun_by(launcher: &str, title: &str) -> String {
    match launcher.split_once(':') {
        Some(("session", _)) if !title.is_empty() => format!("from {title}"),
        Some(("session", _)) => "by another session".into(),
        Some(("app", _)) => format!("by {}", launcher_label(launcher, "")),
        _ => String::new(),
    }
}

/// What the place of a live session in the list goes by.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Kin {
    pub id: String,
    pub title: String,
    pub launched_by: String,
    pub launcher_title: String,
    pub started_ms: i64,
    pub working: bool,
    /// The filter keeps it.
    pub shown: bool,
    /// Since when its oldest request waits; 0 without one.
    pub asks_ms: i64,
}

/// A session in its place.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Placed {
    pub id: String,
    /// How far under the one that began its family.
    pub depth: u32,
    /// Who began it, where the row over it does not say so.
    pub by: String,
}

#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Arranged {
    pub needs: Vec<Placed>,
    pub working: Vec<Placed>,
    pub ready: Vec<Placed>,
}

/// The live sessions in the order that every client lists them, of `all` that run. What needs a person is first, whoever began
/// it, the one that waits longest on top. The rest stands by family: what a session started under it, in the order that it was
/// started, each at the nearest of those over it that is in the list. A family is at work while one of it is, so that nothing at
/// work is under *ready*; the latest begun is first.
#[uniffi::export]
pub fn arrange(all: Vec<Kin>) -> Arranged {
    let known: HashMap<&str, &Kin> = all.iter().map(|k| (k.id.as_str(), k)).collect();
    let starter = |k: &Kin| k.launched_by.strip_prefix("session:").map(str::to_string);
    // As it is called now, or as the hub said when that one is not among those that run.
    let by = |k: &Kin| {
        let now = starter(k).and_then(|id| known.get(id.as_str()).map(|s| s.title.as_str()));
        begun_by(&k.launched_by, now.filter(|t| !t.is_empty()).unwrap_or(&k.launcher_title))
    };
    let mut out = Arranged::default();
    let mut asking: Vec<&Kin> = all.iter().filter(|k| k.shown && k.asks_ms > 0).collect();
    asking.sort_by(|a, b| a.asks_ms.cmp(&b.asks_ms).then_with(|| a.id.cmp(&b.id)));
    out.needs = asking.into_iter().map(|k| Placed { id: k.id.clone(), depth: 0, by: by(k) }).collect();

    let stands = |k: &&Kin| k.shown && k.asks_ms == 0;
    let mut under: HashMap<&str, Vec<&Kin>> = HashMap::new();
    let mut first: Vec<&Kin> = Vec::new();
    for k in all.iter().filter(stands) {
        // Over one that asks, or that the filter leaves out, to the next.
        let mut above = starter(k);
        let mut over = None;
        for _ in 0..all.len() {
            // Older than what it started, whatever a hub says, so that there is no circle.
            let older = |s: &&&Kin| (s.started_ms, &s.id) < (k.started_ms, &k.id);
            let Some(s) = above.as_deref().and_then(|id| known.get(id)).filter(older) else { break };
            if stands(s) {
                over = Some(s.id.as_str());
                break;
            }
            above = starter(s);
        }
        match over {
            Some(id) => under.entry(id).or_default().push(k),
            None => first.push(k),
        }
    }
    under.values_mut().for_each(|u| u.sort_by(|a, b| (a.started_ms, &a.id).cmp(&(b.started_ms, &b.id))));
    first.sort_by(|a, b| b.started_ms.cmp(&a.started_ms).then_with(|| a.id.cmp(&b.id)));
    for k in first {
        let (mut family, mut works, mut next) = (Vec::new(), false, vec![(k, 0, None)]);
        while let Some((k, depth, over)) = next.pop() {
            works |= k.working;
            let said = if over.is_some() && starter(k).as_deref() == over { String::new() } else { by(k) };
            family.push(Placed { id: k.id.clone(), depth, by: said });
            let its = under.remove(k.id.as_str()).unwrap_or_default();
            next.extend(its.into_iter().rev().map(|u| (u, depth + 1, Some(k.id.as_str()))));
        }
        if works { &mut out.working } else { &mut out.ready }.extend(family);
    }
    out
}

/// Whether a session is at work: Claude on a turn, or shells it started still running in the
/// background (as Claude Code keeps it busy with them); listed with the working ones.
#[uniffi::export]
pub fn session_working(session: &SessionInfo) -> bool {
    session.ended_ms.is_none()
        && (session.busy || !session.agents.is_empty() || session.background_tasks.iter().any(|t| t.running()))
}

/// The repository a session is of, to be told from every other: `github.com/some/app`, or where nobody says that its
/// folder's name.
#[uniffi::export]
pub fn repo_of(session: &SessionInfo) -> String {
    if session.remote.is_empty() { session_repo(&session.cwd, &session.git_branch) } else { session.remote.clone() }
}

/// The same in short, for a line: `app`.
#[uniffi::export]
pub fn repo_name(session: &SessionInfo) -> String {
    let of = repo_of(session);
    of.rsplit('/').next().unwrap_or_default().to_string()
}

/// Whether a filter's repository is a session's; one that was kept from before has the short name.
pub fn in_repo(session: &SessionInfo, repo: &str) -> bool {
    repo_of(session) == repo || repo_name(session) == repo
}

/// The repository that a folder is likely of, by its name: a worktree's folder is often named after its branch (or is
/// `main`), and then it is the folder above. For a folder that no session has said more of.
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

/// A request in one line, for a list: `Bash  git push`, `Question  Which one?`. What is not in the line is said before what
/// is: `Bash without its sandbox, 3 lines  git status`.
#[uniffi::export]
pub fn pending_line(p: &PendingInfo) -> String {
    if p.question {
        return format!("Question  {}", crate::asked::shown_name(p.summary.lines().next().unwrap_or_default()));
    }
    let lines = crate::asked::asked(p);
    let count = |kinds: &[AskedKind]| lines.iter().filter(|l| kinds.contains(&l.kind)).count();
    let first =
        lines.first().map(|l| if l.name.is_empty() { l.text.clone() } else { format!("{}: {}", l.name, l.text) });
    let mut name = crate::asked::visible(&p.tool_name).0;
    if p.sandbox_off {
        name += " without its sandbox";
    }
    let mut more = |n: usize, what: &str| {
        if n > 0 {
            name += &format!(", {n} {what}{}", if n == 1 { "" } else { "s" });
        }
    };
    let command = count(&[AskedKind::What]);
    more(if command > 1 { command } else { 0 }, "line");
    more(count(&[AskedKind::Added, AskedKind::Removed]), "line");
    let inputs = count(&[AskedKind::Input]);
    more(if p.summary.is_empty() { inputs.saturating_sub(1) } else { inputs }, "more input");
    format!("{name}  {}", first.unwrap_or_default())
}

/// The file that a request is about, which its [`pending_line`] ends with. Where there is no room for all of it, its end is
/// what tells it from another.
#[uniffi::export]
pub fn pending_file(p: &PendingInfo) -> Option<String> {
    let first = crate::asked::asked(p).into_iter().next().filter(|l| l.kind == AskedKind::Path && !p.question);
    first.map(|l| l.text)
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

    fn kin(id: &str, by: &str, started_ms: i64) -> Kin {
        Kin {
            id: id.into(),
            title: format!("the {id}"),
            launched_by: by.into(),
            started_ms,
            shown: true,
            ..Default::default()
        }
    }

    fn said(all: &[Kin]) -> [Vec<String>; 3] {
        let a = arrange(all.to_vec());
        let one = |p: &Placed| format!("{}{} {}", "  ".repeat(p.depth as usize), p.id, p.by).trim_end().to_string();
        [a.needs, a.working, a.ready].map(|s| s.iter().map(one).collect())
    }

    /// What a session started stands under it, three deep; one that asks leaves its place and says whom it is from.
    #[test]
    fn a_family_stands_together_and_what_needs_a_person_is_first() {
        let mut all = vec![
            kin("release", "client:phone", 1),
            kin("notes", "session:release", 5),
            kin("linux", "session:release", 3),
            kin("deeper", "session:linux", 6),
            kin("deepest", "session:deeper", 7),
            kin("other", "client:phone", 9),
        ];
        let family = ["release", "  linux", "    deeper", "      deepest", "  notes"];
        assert_eq!(said(&all), [vec![], vec![], [&["other"], &family[..]].concat()].map(|v: Vec<&str>| v));
        // One of them at work brings its family to what works, and only that.
        all[4].working = true;
        assert_eq!(said(&all), [vec![], family.to_vec(), vec!["other"]]);
        // One in the middle asks: what it started stays with the family, and says whom it is from.
        all[2].asks_ms = 50;
        assert_eq!(said(&all)[0], ["linux from the release"]);
        assert_eq!(said(&all)[1], ["release", "  notes", "  deeper from the linux", "    deepest"]);
        // Two that ask: the one that waits longer is on top, whatever family it is of.
        all[5].asks_ms = 40;
        assert_eq!(said(&all)[0], ["other", "linux from the release"]);
        // The first of a family asks: the others stand by themselves, the latest first.
        all[2].asks_ms = 0;
        all[0].asks_ms = 60;
        let now = said(&all);
        assert_eq!(now[1], ["linux from the release", "  deeper", "    deepest"]);
        assert_eq!(now[2], ["notes from the release"]);
    }

    #[test]
    fn one_whose_starter_is_not_in_the_list_stands_by_itself_and_says_what_is_known() {
        let gone = Kin { launcher_title: "Prepare release 2.4".into(), ..kin("notes", "session:over", 2) };
        let unseen = kin("linux", "session:nobodys", 3);
        let app = kin("report", "app:notes.3f9c21ab", 1);
        assert_eq!(
            said(&[gone, unseen, app])[2],
            ["linux by another session", "notes from Prepare release 2.4", "report by notes"]
        );
        // The filter leaves the one in the middle out, or all but the last.
        let mut all = vec![kin("a", "client:phone", 1), kin("b", "session:a", 2), kin("c", "session:b", 3)];
        all[1].shown = false;
        assert_eq!(said(&all)[2], ["a", "  c from the b"]);
        all[0].shown = false;
        assert_eq!(said(&all)[2], ["c from the b"]);
        // No circle, whatever a hub says.
        let round = [kin("x", "session:y", 1), kin("y", "session:x", 2), kin("z", "session:z", 3)];
        assert_eq!(said(&round).concat().len(), 3, "and nobody is lost");
        assert_eq!(launcher_label("app:notes.3f9c21ab", ""), "notes");
    }

    /// By this phone: what its sessions started too, or a request of theirs would be out of sight.
    #[test]
    fn a_filter_by_who_launched_keeps_what_those_started() {
        let by = |launched_by: &str, first: &str| SessionInfo {
            launched_by: launched_by.into(),
            launched_first: first.into(),
            ..Default::default()
        };
        let you = SessionsFilter { launcher: YOU.into(), ..Default::default() };
        let keeps = |s: &SessionInfo| filter_matches(&you, s, "client:phone".into(), true);
        assert!(keeps(&by("client:phone", "client:phone")) && keeps(&by("session:s_1", "client:phone")));
        assert!(!keeps(&by("session:s_1", "client:desk")) && !keeps(&by("session:s_1", "")));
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
            ..Default::default()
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
        // What the hub says goes before what a folder is called.
        let at = |cwd: &str, remote: &str| SessionInfo { cwd: cwd.into(), remote: remote.into(), ..Default::default() };
        let (one, other, old) = (at("/w/app", "github.com/some/app"), at("/x/app", "h/their/app"), at("/y/app", ""));
        assert_eq!([repo_of(&one), repo_of(&other), repo_of(&old)], ["github.com/some/app", "h/their/app", "app"]);
        assert_eq!([repo_name(&one), repo_name(&other), repo_name(&old)], ["app", "app", "app"]);
        assert!(
            in_repo(&one, "github.com/some/app") && !in_repo(&other, "github.com/some/app") && in_repo(&one, "app")
        );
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
        let days = history_days(items, now, 3600);
        assert_eq!(
            days.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(),
            ["Today", "Yesterday", "Sunday 6 December"]
        );
        assert_eq!(days[0].groups.len(), 1);
        assert_eq!(days[0].groups[0].continued[0].session.id, "c");
    }

    #[test]
    fn a_question_is_read_summed_up_and_answered_by_number_or_in_words() {
        let input = r#"{"questions":[{"question":"Which?","header":"Pick","options":[{"label":"A","description":"first"},{"label":"B"}]}]}"#;
        let qs = questions_of(input);
        assert_eq!(
            (qs[0].options.clone(), qs[0].descriptions.clone()),
            (vec!["A".to_string(), "B".into()], vec!["first".to_string(), String::new()])
        );
        let p = PendingInfo { question: true, questions: qs, summary: "Which?".into(), ..Default::default() };
        assert_eq!(pending_line(&p), "Question  Which?");
        let bash = PendingInfo { tool_name: "Bash".into(), summary: "git push\nmore".into(), ..Default::default() };
        assert_eq!(pending_line(&bash), "Bash, 2 lines  git push");
        let one = PendingInfo { summary: "git push\n".into(), sandbox_off: true, ..bash };
        assert_eq!(pending_line(&one), "Bash without its sandbox  git push");
        assert_eq!(pending_file(&one), None);
        let change = Some("- a\n+ b".to_string());
        let edit = PendingInfo {
            tool_name: "Edit".into(),
            kind: crate::ToolKind::Edit,
            summary: "/w/src/a.rs".into(),
            change,
            ..Default::default()
        };
        assert_eq!(pending_line(&edit), "Edit, 2 lines  /w/src/a.rs");
        assert_eq!(pending_file(&edit).as_deref(), Some("/w/src/a.rs"));
        let inputs = [("to", "crew"), ("body", "x")].map(|(n, v)| crate::CallInput { name: n.into(), value: v.into() });
        let mcp = PendingInfo { tool_name: "mcp__a__b".into(), inputs: inputs.to_vec(), ..Default::default() };
        assert_eq!(pending_line(&mcp), "mcp__a__b, 1 more input  to: crew");
        assert_eq!(typed_answer(&p, "2."), Some(HashMap::from([("Which?".to_string(), vec!["B".to_string()])])));
        assert_eq!(
            typed_answer(&p, "neither"),
            Some(HashMap::from([("Which?".to_string(), vec!["neither".to_string()])]))
        );
    }
}
