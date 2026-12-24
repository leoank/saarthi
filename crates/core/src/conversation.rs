//! A session's events as a conversation a person reads: what they asked, what Claude said,
//! thought and did, and what the daemon knows. What a transcript's line means is the harness's to
//! say ([`saarthi_harness::claude::facts`]); hooks mostly repeat the transcript and are shown only
//! where they add something (EXP-20261016-rq1402, EXP-20261017-rwda0a).

use std::collections::BTreeMap;

use saarthi_harness::claude::facts;
use saarthi_harness::fact::{self, ToolStatus};
use saarthi_proto::event::v1::{Event, EventSource};
use serde_json::Value;

/// How [`items`] turns events into items. The app keeps the items it has converted on disk
/// and streams only the events after them, so raise this whenever an event would now become
/// different items: the app drops a session's cache written under another number and reads
/// the session again. 2: a compaction's summary is its own item, no longer a prompt. 3: a tool
/// call's headline is kept whole, no longer cut at 200 characters. 4: an AskUserQuestion's
/// detail is its questions with their options, as JSON. 5: that JSON is no longer cut at 4,000
/// characters.
pub const ITEMS_VERSION: u32 = 5;

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Role {
    User,
    Assistant,
    /// Claude's thinking, folded by default.
    Thinking,
    /// Claude calling a tool: `tool` names it, `text` is the one input a person cares about,
    /// `detail` the rest worth a look (an edit's diff, a file's content, an agent's prompt).
    Tool,
    /// What a tool returned, clipped; `error` when the tool failed.
    ToolResult,
    /// Claude Code's own notices: slash commands, compaction, held messages, notifications.
    System,
    /// The summary Claude Code writes for itself when it compacts the conversation (a
    /// `user` line with `isCompactSummary`, EXP-20261128-rjdjkt): not the person's, folded
    /// by default.
    Compaction,
    /// Facts only the daemon knows, such as an interrupted turn.
    Daemon,
    /// A turn's time and tokens, after Claude's reply: "14 s · 3.2k in · 410 out · $0.01".
    Turn,
}

/// Token totals for one model over a session, as the daemon counts them (once per message
/// id, subagents included), with a cost estimate from [`price`].
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct ModelTotals {
    pub model: String,
    pub messages: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// An estimate from a price table by model family; 0 for an unknown model.
    pub cost_usd: f64,
}

/// Dollars per million tokens: input, output, cache read, cache write. By family, since
/// model ids carry dates; kept here until the hub carries a table of its own (ADR-0030).
fn price(model: &str) -> Option<[f64; 4]> {
    let m = model.to_ascii_lowercase();
    if m.contains("haiku") {
        Some([1.0, 5.0, 0.1, 1.25])
    } else if m.contains("sonnet") {
        Some([3.0, 15.0, 0.3, 3.75])
    } else if m.contains("opus") || m.contains("fable") || m.contains("mythos") {
        Some([15.0, 75.0, 1.5, 18.75])
    } else {
        None
    }
}

impl ModelTotals {
    fn from_daemon(model: &str, v: &Value) -> Self {
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        let mut t = ModelTotals {
            model: model.to_string(),
            messages: n("messages"),
            input_tokens: n("input_tokens"),
            output_tokens: n("output_tokens"),
            cache_read_tokens: n("cache_read_input_tokens"),
            cache_write_tokens: n("cache_creation_input_tokens"),
            cost_usd: 0.0,
        };
        t.cost_usd = t.cost();
        t
    }

    fn cost(&self) -> f64 {
        match price(&self.model) {
            Some([i, o, r, w]) => {
                (self.input_tokens as f64 * i
                    + self.output_tokens as f64 * o
                    + self.cache_read_tokens as f64 * r
                    + self.cache_write_tokens as f64 * w)
                    / 1e6
            }
            None => 0.0,
        }
    }

    fn minus(&self, before: &ModelTotals) -> ModelTotals {
        let mut t = ModelTotals {
            model: self.model.clone(),
            messages: self.messages.saturating_sub(before.messages),
            input_tokens: self.input_tokens.saturating_sub(before.input_tokens),
            output_tokens: self.output_tokens.saturating_sub(before.output_tokens),
            cache_read_tokens: self.cache_read_tokens.saturating_sub(before.cache_read_tokens),
            cache_write_tokens: self.cache_write_tokens.saturating_sub(before.cache_write_tokens),
            cost_usd: 0.0,
        };
        t.cost_usd = t.cost();
        t
    }
}

/// The daemon's usage totals by model, as a `usage` event's payload carries them.
pub fn totals(usage_json: &str) -> Vec<ModelTotals> {
    let v: Value = serde_json::from_str(usage_json).unwrap_or_default();
    v.as_object().into_iter().flatten().map(|(m, t)| ModelTotals::from_daemon(m, t)).collect()
}

/// The running state a session's stream needs beyond one event: the daemon's usage
/// totals, and where the current turn started, so each `turn_duration` line becomes a
/// `Turn` item with that turn's time and tokens (EXP-20261025-25f8mm).
#[derive(Debug, Default)]
pub struct Conversation {
    totals: BTreeMap<String, ModelTotals>,
    turn_start: BTreeMap<String, ModelTotals>,
    /// Whether `totals` changed since the last time they were taken.
    changed: bool,
    /// How full the context was when the node last asked, not yet taken (ADR-0061).
    context: Option<ContextUsage>,
    /// The session's queued prompts when the node last reported them, not yet taken.
    queue: Option<Vec<QueuedPrompt>>,
    /// The model and effort the session last replied with or was switched to, and what was
    /// last handed on.
    model: Option<ModelInUse>,
    model_sent: Option<ModelInUse>,
    /// A page that starts partway through the session: its first turn counts from the
    /// totals the node reported before it, which come first, so the turn starts there.
    unsettled: bool,
}

/// The model a session replies with and its reasoning effort, as its transcript says (phase
/// PHS-20261117-f22kxe item 18): `label` as people say it ("Opus 5.5"), `effort` as Claude
/// Code writes it (`low` to `max`), empty when not known.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ModelInUse {
    pub label: String,
    pub effort: String,
}

/// "Opus 5.5" for `claude-opus-5-5`, "Haiku 4.5" for `claude-haiku-4-5-20251001`: the family
/// and its version, without the date or a context suffix; anything else as it is.
pub fn model_label(id: &str) -> String {
    let bare = id.split('[').next().unwrap_or(id).trim();
    let Some(rest) = bare.strip_prefix("claude-") else {
        return bare.to_string();
    };
    let mut parts = rest.split('-');
    let family = parts.next().unwrap_or_default();
    let version: Vec<&str> = parts.take_while(|p| p.len() < 6 && p.chars().all(|c| c.is_ascii_digit())).collect();
    let mut name: String = family.chars().take(1).flat_map(char::to_uppercase).chain(family.chars().skip(1)).collect();
    if !version.is_empty() {
        name.push(' ');
        name.push_str(&version.join("."));
    }
    name
}

/// A prompt the node holds until its session is next idle (phase PHS-20261117-f22kxe item 7).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct QueuedPrompt {
    pub id: String,
    pub text: String,
    pub time_ms: i64,
}

/// How full a spawned session's context is, as Claude Code reports it after a turn: the
/// tokens in use and the window before it compacts.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ContextUsage {
    pub used_tokens: u64,
    pub max_tokens: u64,
}

impl Conversation {
    /// A conversation resumed after a cached part: the totals so far are the start of the
    /// next turn.
    pub fn seeded(totals: Vec<ModelTotals>) -> Self {
        let map: BTreeMap<String, ModelTotals> = totals.into_iter().map(|t| (t.model.clone(), t)).collect();
        Self {
            turn_start: map.clone(),
            totals: map,
            changed: false,
            context: None,
            queue: None,
            model: None,
            model_sent: None,
            unsettled: false,
        }
    }

    /// A conversation from a page partway through a session (phase PHS-20261117-f22kxe item
    /// 9): the reports before its first line seed its totals.
    pub fn paged() -> Self {
        Self { unsettled: true, ..Self::default() }
    }

    /// The items one event shows as, with the turn and usage state applied.
    pub fn push(&mut self, e: &Event) -> Vec<Item> {
        if self.unsettled && e.source() != EventSource::Daemon {
            self.unsettled = false;
            self.turn_start = self.totals.clone();
        }
        if e.source() == EventSource::Daemon && e.kind == "context" {
            let v: Value = serde_json::from_str(&e.payload_json).unwrap_or_default();
            if let (Some(used), Some(max)) = (v["total_tokens"].as_u64(), v["max_tokens"].as_u64()) {
                self.context = Some(ContextUsage { used_tokens: used, max_tokens: max });
            }
            return Vec::new();
        }
        if e.source() == EventSource::Daemon && e.kind == "queue" {
            let v: Value = serde_json::from_str(&e.payload_json).unwrap_or_default();
            let items = v["items"].as_array().into_iter().flatten();
            self.queue = Some(
                items
                    .map(|q| QueuedPrompt {
                        id: q["id"].as_str().unwrap_or_default().to_string(),
                        text: q["text"].as_str().unwrap_or_default().to_string(),
                        time_ms: q["time_ms"].as_i64().unwrap_or_default(),
                    })
                    .collect(),
            );
            return Vec::new();
        }
        if e.source() == EventSource::Daemon && e.kind == "usage" {
            let v: Value = serde_json::from_str(&e.payload_json).unwrap_or_default();
            if let Some(map) = v.as_object() {
                self.totals = map.iter().map(|(m, t)| (m.clone(), ModelTotals::from_daemon(m, t))).collect();
                self.changed = true;
            }
            return Vec::new();
        }
        if e.source() == EventSource::Transcript {
            let v: Value = serde_json::from_str(&e.payload_json).unwrap_or_default();
            self.note_model(&e.kind, &v);
            if e.kind == "system" && v["subtype"] == "turn_duration" {
                let ms = v["durationMs"].as_u64().unwrap_or(0);
                let spent: Vec<ModelTotals> = self
                    .totals
                    .values()
                    .map(|t| t.minus(self.turn_start.get(&t.model).unwrap_or(&ModelTotals::default())))
                    .filter(|t| t.messages > 0)
                    .collect();
                self.turn_start = self.totals.clone();
                return vec![Item {
                    seq: e.seq,
                    time_ms: facts::written(&v).unwrap_or(e.time_ms),
                    role: Role::Turn,
                    tool: String::new(),
                    text: turn_line(ms, &spent),
                    detail: None,
                    diff: None,
                    error: false,
                }];
            }
            return line_items(e, &v);
        }
        items(e)
    }

    /// How full the context is, when the node reported it since the last call.
    pub fn take_context(&mut self) -> Option<ContextUsage> {
        self.context.take()
    }

    /// Keeps the model and effort a transcript line names.
    fn note_model(&mut self, kind: &str, line: &Value) {
        let Some((id, effort)) = facts::model(kind, line) else { return };
        let current = self.model.take().unwrap_or(ModelInUse { label: String::new(), effort: String::new() });
        self.model = Some(ModelInUse {
            label: id.map(|id| model_label(&id)).unwrap_or(current.label),
            effort: effort.unwrap_or(current.effort),
        });
    }

    /// The model and effort, when they changed since the last call.
    pub fn take_model(&mut self) -> Option<ModelInUse> {
        let now = self.model.clone()?;
        if self.model_sent.as_ref() == Some(&now) {
            return None;
        }
        self.model_sent = Some(now.clone());
        Some(now)
    }

    /// The session's queued prompts, when the node reported them since the last call.
    pub fn take_queue(&mut self) -> Option<Vec<QueuedPrompt>> {
        self.queue.take()
    }

    /// The session's totals by model when they changed since the last call.
    pub fn take_totals(&mut self) -> Option<Vec<ModelTotals>> {
        if !self.changed {
            return None;
        }
        self.changed = false;
        Some(self.totals.values().cloned().collect())
    }
}

/// "14 s · 22 in · 410 out · 48k cached · $0.01", with the words `/cost` uses: "in" is
/// uncached input only; the cached context is its own figure.
fn turn_line(ms: u64, spent: &[ModelTotals]) -> String {
    let mut parts = vec![duration(ms)];
    let input: u64 = spent.iter().map(|t| t.input_tokens).sum();
    let output: u64 = spent.iter().map(|t| t.output_tokens).sum();
    let cached: u64 = spent.iter().map(|t| t.cache_read_tokens + t.cache_write_tokens).sum();
    let cost: f64 = spent.iter().map(|t| t.cost_usd).sum();
    if input + output + cached > 0 {
        parts.push(format!("{} in", thousands(input)));
        parts.push(format!("{} out", thousands(output)));
    }
    if cached > 0 {
        parts.push(format!("{} cached", thousands(cached)));
    }
    if cost > 0.0 {
        parts.push(dollars(cost));
    }
    parts.join(" · ")
}

pub fn duration(ms: u64) -> String {
    match ms {
        0..=999 => format!("{ms} ms"),
        1000..=59_999 => format!("{:.1} s", ms as f64 / 1000.0),
        _ => format!("{} min {} s", ms / 60_000, (ms % 60_000) / 1000),
    }
}

/// A turn's time so far, in whole seconds as Claude Code counts it under its box: "45s",
/// "2m 36s", "1h 4m" (phase PHS-20261214-rk9bm8 item 30).
#[uniffi::export]
pub fn elapsed(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

pub fn thousands(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1000..=999_999 => format!("{:.1}k", n as f64 / 1000.0),
        _ => format!("{:.2}M", n as f64 / 1e6),
    }
}

pub fn dollars(usd: f64) -> String {
    if usd < 0.01 { format!("${usd:.3}") } else { format!("${usd:.2}") }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Item {
    pub seq: u64,
    pub time_ms: i64,
    pub role: Role,
    /// The tool's short name for a `Tool` item; empty otherwise.
    pub tool: String,
    pub text: String,
    /// What a tap reveals, when there is more than the headline.
    pub detail: Option<String>,
    /// For a tool result: the unified diff of the files the call changed, as Claude Code
    /// computes it (`toolUseResult.bashEditDiff` for Bash, `structuredPatch` for an edit),
    /// one `=== path` header per file, hunks as `@@` lines and ` `, `-`, `+` lines.
    pub diff: Option<String>,
    pub error: bool,
}

/// The items one event shows as; most events show as none or one.
pub fn items(e: &Event) -> Vec<Item> {
    let v: Value = serde_json::from_str(&e.payload_json).unwrap_or_default();
    match (e.source(), e.kind.as_str()) {
        (EventSource::Transcript, _) => line_items(e, &v),
        (EventSource::Hook, "Notification") => {
            // A permission prompt shows as the pending card and an idle prompt as the
            // session's state; the other notifications (auth, elicitation) are news.
            let routine = matches!(v["notification_type"].as_str(), Some("permission_prompt" | "idle_prompt"));
            let news = v["message"].as_str().filter(|_| !routine);
            news.map(|m| said(e, e.time_ms, Role::System, m.to_string())).into_iter().collect()
        }
        (EventSource::Daemon, "interrupted") => vec![said(e, e.time_ms, Role::Daemon, "Interrupted".into())],
        (EventSource::Daemon, "killed") => vec![said(e, e.time_ms, Role::Daemon, "Killed".into())],
        _ => Vec::new(),
    }
}

fn said(e: &Event, time_ms: i64, role: Role, text: String) -> Item {
    Item { seq: e.seq, time_ms, role, tool: String::new(), text, detail: None, diff: None, error: false }
}

/// The items of a transcript's line, a call and its result apart as the rows want them. The time is when
/// Claude Code wrote it; the event's is when the node read it, which after a restart is late.
fn line_items(e: &Event, line: &Value) -> Vec<Item> {
    let time_ms = facts::written(line).unwrap_or(e.time_ms);
    let item = |i: fact::Item| {
        let role = match i.role {
            fact::Role::User => Role::User,
            fact::Role::Assistant => Role::Assistant,
            fact::Role::Thinking => Role::Thinking,
            fact::Role::Tool => Role::Tool,
            fact::Role::Notice => Role::System,
            fact::Role::Summary => Role::Compaction,
            fact::Role::Output => Role::ToolResult,
        };
        match i.tool {
            None => said(e, time_ms, role, i.text),
            Some(t) if t.status == ToolStatus::Running => {
                Item { tool: t.name, detail: t.detail, ..said(e, time_ms, role, t.input) }
            }
            Some(t) => Item {
                diff: t.diff,
                error: t.status == ToolStatus::Failed,
                ..said(e, time_ms, Role::ToolResult, t.output.unwrap_or_default())
            },
        }
    };
    facts::items(&e.kind, &e.line_id, line).into_iter().map(item).collect()
}

/// The answers in an AskUserQuestion's result, as Claude Code writes them: `User has
/// answered your questions: "question"="answer", "question"="answer". ...`; (question,
/// answer) pairs, an answer of several picks joined by ", ".
pub fn question_answers(result: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = result;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(mid) = after.find("\"=\"") else { break };
        let question = &after[..mid];
        let tail = &after[mid + 3..];
        // the answer ends at the quote before `, "`, `. ` or the end
        let end = tail
            .match_indices('"')
            .map(|(i, _)| i)
            .find(|&i| {
                let next = &tail[i + 1..];
                next.is_empty() || next.starts_with(", \"") || next.starts_with('.') || next.starts_with(' ')
            })
            .unwrap_or(tail.len());
        out.push((question.to_string(), tail[..end].to_string()));
        rest = &tail[(end + 1).min(tail.len())..];
    }
    out
}

/// The input a person decides on: a command, a path, a URL, a pattern or a question.
pub fn key_input(input: &Value) -> Option<String> {
    ["command", "file_path", "url", "pattern", "description"]
        .iter()
        .find_map(|k| input[k].as_str())
        .map(str::to_string)
        .or_else(|| input["questions"][0]["question"].as_str().map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(source: EventSource, kind: &str, payload: Value) -> Event {
        Event {
            seq: 7,
            time_ms: 1,
            source: source.into(),
            kind: kind.into(),
            payload_json: payload.to_string(),
            ..Default::default()
        }
    }

    fn user(content: Value) -> Event {
        event(EventSource::Transcript, "user", serde_json::json!({"message": {"role": "user", "content": content}}))
    }

    fn shown(e: Event) -> Vec<(Role, String)> {
        items(&e).into_iter().map(|i| (i.role, i.text)).collect()
    }

    #[test]
    fn an_item_is_timed_by_when_claude_code_wrote_it() {
        let mut e = event(
            EventSource::Transcript,
            "assistant",
            serde_json::json!({"timestamp": "2026-10-25T10:59:10.637Z", "message": {"content": [{"type": "text", "text": "hi"}]}}),
        );
        e.time_ms = 9;
        assert_eq!(items(&e)[0].time_ms, 1_792_925_950_637);
        // A line without one keeps the time the node read it.
        let mut e = event(
            EventSource::Transcript,
            "assistant",
            serde_json::json!({"message": {"content": [{"type": "text", "text": "hi"}]}}),
        );
        e.time_ms = 9;
        assert_eq!(items(&e)[0].time_ms, 9);
    }

    /// A call as it shows: its short name, its one line and its detail.
    fn tool_use(block: &Value) -> (String, String, Option<String>) {
        let mut block = block.clone();
        block["type"] = "tool_use".into();
        let line = serde_json::json!({"message": {"content": [block]}});
        let i = items(&event(EventSource::Transcript, "assistant", line)).remove(0);
        (i.tool, i.text, i.detail)
    }

    #[test]
    fn transcript_lines_become_a_conversation() {
        assert_eq!(shown(user("run the tests".into())), [(Role::User, "run the tests".into())]);
        let assistant = event(
            EventSource::Transcript,
            "assistant",
            serde_json::json!({"message": {"content": [
                {"type": "thinking", "thinking": "hm"},
                {"type": "text", "text": "Running them."},
                {"type": "tool_use", "name": "Bash", "input": {"command": "cargo test", "description": "Run the suite"}}]}}),
        );
        let items = items(&assistant);
        assert_eq!(items[0].role, Role::Thinking);
        assert_eq!(items[1].text, "Running them.");
        assert_eq!(
            (items[2].role.clone(), items[2].tool.as_str(), items[2].text.as_str()),
            (Role::Tool, "Bash", "cargo test")
        );
        assert_eq!(items[2].detail.as_deref(), Some("Run the suite"));
        let heredoc = tool_use(
            &serde_json::json!({"name": "Bash", "input": {"command": "cat > a.txt <<'EOF'\nalpha\nbeta\nEOF", "description": "Write a.txt"}}),
        );
        assert_eq!(heredoc.1, "cat > a.txt <<'EOF'");
        assert_eq!(heredoc.2.as_deref(), Some("cat > a.txt <<'EOF'\nalpha\nbeta\nEOF"));
        // Edits and scripts are kept whole well past other details, for the full-screen view.
        let long = "line\n".repeat(2000);
        let script =
            tool_use(&serde_json::json!({"name": "Bash", "input": {"command": format!("cat > a <<'EOF'\n{long}EOF")}}));
        assert!(script.2.unwrap().ends_with("line\nEOF"));
        let write = tool_use(&serde_json::json!({"name": "Write", "input": {"file_path": "a", "content": long}}));
        assert_eq!(write.2.unwrap().lines().count(), 2000);
        let other = tool_use(&serde_json::json!({"name": "Agent", "input": {"description": "d", "prompt": long}}));
        assert_eq!(other.2.unwrap().chars().count(), 4001);
        // a long one-line command is kept whole
        let long = format!("git commit -m \"{}\"", "x".repeat(600));
        let (_, headline, _) = tool_use(&serde_json::json!({"name": "Bash", "input": {"command": long.clone()}}));
        assert_eq!(headline, long);
        let result = user(serde_json::json!([{"type": "tool_result", "content": "x".repeat(5000), "is_error": true}]));
        let r = super::items(&result);
        assert_eq!(r[0].role, Role::ToolResult);
        assert!(r[0].error);
        assert_eq!(r[0].text.chars().count(), 4001);
    }

    #[test]
    fn a_result_carries_the_diff_of_the_files_the_call_changed() {
        let bash = event(
            EventSource::Transcript,
            "user",
            serde_json::json!({"message": {"role": "user", "content": [{"type": "tool_result", "content": "ok"}]},
                "toolUseResult": {"stdout": "ok", "bashEditDiff": {"changedFiles": ["/w/a.rs"], "moreFiles": 1,
                    "files": [{"filePath": "/w/a.rs", "hunks": [{"oldStart": 3, "oldLines": 2, "newStart": 3, "newLines": 2,
                        "lines": [" fn main() {", "-    old();", "+    new();"]}]}]}}}),
        );
        let r = items(&bash);
        assert_eq!(
            r[0].diff.as_deref(),
            Some("=== /w/a.rs\n@@ -3,2 +3,2 @@\n fn main() {\n-    old();\n+    new();\n… 1 more files")
        );
        let edit = event(
            EventSource::Transcript,
            "user",
            serde_json::json!({"message": {"role": "user", "content": [{"type": "tool_result", "content": "The file has been updated"}]},
                "toolUseResult": {"filePath": "/w/b.nix", "structuredPatch": [{"oldStart": 1, "oldLines": 1, "newStart": 1, "newLines": 1,
                    "lines": ["-x", "+y"]}]}}),
        );
        assert_eq!(items(&edit)[0].diff.as_deref(), Some("=== /w/b.nix\n@@ -1,1 +1,1 @@\n-x\n+y"));
        let plain = event(
            EventSource::Transcript,
            "user",
            serde_json::json!({"message": {"role": "user", "content": [{"type": "tool_result", "content": "ok"}]},
                "toolUseResult": {"stdout": "ok"}}),
        );
        assert!(items(&plain)[0].diff.is_none());
    }

    #[test]
    fn tool_calls_name_what_matters() {
        let call = |name: &str, input: Value| tool_use(&serde_json::json!({"name": name, "input": input}));
        // every question with its options (item 25), and the answers read back
        let (_, headline, detail) = call(
            "AskUserQuestion",
            serde_json::json!({"questions": [
            {"header": "Principal", "question": "Who decides?", "multiSelect": false, "options": [{"label": "This machine", "description": "per backend"}, {"label": "Machine + user"}]},
            {"question": "Which backends?", "multiSelect": true, "options": [{"label": "tailnet"}, {"label": "iroh"}]}]}),
        );
        assert_eq!(headline, "Who decides?");
        let qs = crate::lists::questions_of(detail.as_deref().unwrap());
        assert_eq!(
            (qs.len(), qs[0].header.as_str(), qs[0].options.len(), qs[1].multi_select),
            (2, "Principal", 2, true)
        );
        // however long, as one cut short is no JSON (it was at 4,000 characters)
        let options: Vec<Value> =
            (0..4).map(|n| serde_json::json!({"label": format!("{n}"), "description": "d".repeat(1500)})).collect();
        let (.., detail) =
            call("AskUserQuestion", serde_json::json!({"questions": [{"question": "Which?", "options": options}]}));
        assert_eq!(crate::lists::questions_of(detail.as_deref().unwrap())[0].options.len(), 4);
        assert_eq!(
            question_answers(
                r#"User has answered your questions: "Who decides?"="This machine", "Which backends?"="tailnet, iroh". You can now continue."#
            ),
            vec![
                ("Who decides?".to_string(), "This machine".to_string()),
                ("Which backends?".to_string(), "tailnet, iroh".to_string())
            ]
        );
        assert_eq!(
            call("Edit", serde_json::json!({"file_path": "a.rs", "old_string": "x\nz", "new_string": "y"})),
            ("Edit".into(), "a.rs".into(), Some("- x\n- z\n+ y".into()))
        );
        assert_eq!(
            call("WebSearch", serde_json::json!({"query": "tsnet android", "mode": "standard"})).1,
            "tsnet android"
        );
        assert_eq!(call("Grep", serde_json::json!({"pattern": "fn main", "path": "src"})).1, "fn main in src");
        let mcp = call("mcp__plugin_x_playwright__browser_navigate", serde_json::json!({"url": "http://h"}));
        assert_eq!((mcp.0.as_str(), mcp.1.as_str()), ("browser_navigate", "http://h"));
        let todo = call(
            "TodoWrite",
            serde_json::json!({"todos": [{"content": "a", "status": "completed"}, {"content": "b", "status": "pending"}]}),
        );
        assert_eq!((todo.1.as_str(), todo.2.as_deref()), ("2 todos", Some("[x] a\n[ ] b")));
        let unknown = call("Frob", serde_json::json!({"n": 3, "what": "thing"}));
        assert_eq!(unknown.1, "thing");
        assert!(unknown.2.is_some());
    }

    #[test]
    fn what_claude_code_writes_into_user_lines_is_made_readable() {
        let peer = "Another Claude session sent a message:\nReply with just the word osprey.\n\nThis came from another Claude session \u{2014} not typed by your user.";
        assert_eq!(shown(user(peer.into())), [(Role::User, "Reply with just the word osprey.".into())]);
        let note = "<task-notification>\n<task-id>a0</task-id>\n<status>completed</status>\n<summary>Agent \"Verify hooks\" finished</summary>\n<result>…</result>\n</task-notification>";
        assert_eq!(
            shown(user(note.into())),
            [(Role::System, "Background task: Agent \"Verify hooks\" finished".into())]
        );
        let cmd = "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args>haiku</command-args>";
        assert_eq!(shown(user(cmd.into())), [(Role::System, "/model haiku".into())]);
        let prompted = "<command-message>yajna:project</command-message>\n<command-name>/yajna:project</command-name>\n<command-args>green tea steeping</command-args>";
        assert_eq!(shown(user(prompted.into())), [(Role::User, "/yajna:project green tea steeping".into())]);
        assert!(shown(user("<local-command-stdout>(no content)</local-command-stdout>".into())).is_empty());
        assert_eq!(
            shown(user("<local-command-stdout>\u{1b}[2mCompacted\u{1b}[22m</local-command-stdout>".into())),
            [(Role::ToolResult, "Compacted".into())]
        );
        assert!(shown(user("<local-command-caveat>The command below…</local-command-caveat>".into())).is_empty());
        assert_eq!(shown(user("<bash-input>pwd</bash-input>".into())), [(Role::User, "! pwd".into())]);
        assert_eq!(
            shown(user("<bash-stdout>/tmp</bash-stdout><bash-stderr></bash-stderr>".into())),
            [(Role::ToolResult, "/tmp".into())]
        );
        assert_eq!(
            shown(user(serde_json::json!([{"type": "text", "text": "[Request interrupted by user]"}]))),
            [(Role::System, "Interrupted".into())]
        );
        assert_eq!(
            shown(user("fix it\n<system-reminder>be careful</system-reminder>".into())),
            [(Role::User, "fix it".into())]
        );
        let meta = event(
            EventSource::Transcript,
            "user",
            serde_json::json!({"isMeta": true, "message": {"role": "user", "content": [{"type": "text", "text": "Base directory for this skill: /x"}]}}),
        );
        assert!(shown(meta).is_empty());
        let image = user(
            serde_json::json!([{"type": "tool_result", "content": [{"type": "image", "source": {"data": "AAAA"}}, {"type": "text", "text": "ok"}]}]),
        );
        assert_eq!(shown(image), [(Role::ToolResult, "[image]\nok".into())]);
    }

    #[test]
    fn turns_get_their_time_and_tokens_from_usage_and_turn_duration() {
        let mut c = Conversation::default();
        let usage = |seq: u64, input: u64, output: u64| Event {
            seq,
            payload_json: serde_json::json!({"claude-haiku-4-5": {"messages": seq, "input_tokens": input,
                "output_tokens": output, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 0}})
            .to_string(),
            ..event(EventSource::Daemon, "usage", serde_json::json!({}))
        };
        assert!(c.push(&usage(1, 2000, 400)).is_empty());
        let totals = c.take_totals().unwrap();
        assert_eq!((totals[0].input_tokens, totals[0].output_tokens), (2000, 400));
        assert!((totals[0].cost_usd - (2000.0 * 1.0 + 400.0 * 5.0 + 1000.0 * 0.1) / 1e6).abs() < 1e-9);
        assert!(c.take_totals().is_none(), "unchanged since");
        let context = Event {
            payload_json: r#"{"total_tokens":16804,"max_tokens":1000000,"percentage":2.0}"#.into(),
            ..event(EventSource::Daemon, "context", serde_json::json!({}))
        };
        assert!(c.push(&context).is_empty());
        assert_eq!(c.take_context(), Some(ContextUsage { used_tokens: 16804, max_tokens: 1_000_000 }));
        assert_eq!(c.take_context(), None);
        let turn = c.push(&Event {
            seq: 2,
            ..event(
                EventSource::Transcript,
                "system",
                serde_json::json!({"subtype": "turn_duration", "durationMs": 14_200}),
            )
        });
        assert_eq!(turn[0].role, Role::Turn);
        assert_eq!(turn[0].text, "14.2 s · 2.0k in · 400 out · 1.0k cached · $0.004");
        // The next turn counts only what it added.
        c.push(&usage(3, 2500, 450));
        let turn = c.push(&Event {
            seq: 4,
            ..event(
                EventSource::Transcript,
                "system",
                serde_json::json!({"subtype": "turn_duration", "durationMs": 900}),
            )
        });
        assert_eq!(turn[0].text, "900 ms · 500 in · 50 out · $0.001");
    }

    #[test]
    fn the_model_and_effort_come_from_replies_and_switches() {
        assert_eq!(model_label("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_label("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(model_label("claude-sonnet-5-5[1m]"), "Sonnet 5.5");
        assert_eq!(model_label("gpt-x"), "gpt-x");
        let mut c = Conversation::default();
        let line = |kind: &str, v: serde_json::Value| Event {
            payload_json: v.to_string(),
            ..event(EventSource::Transcript, kind, serde_json::json!({}))
        };
        c.push(&line("assistant", serde_json::json!({"type": "assistant", "effort": "high", "message": {"model": "claude-opus-5-5", "content": []}})));
        assert_eq!(c.take_model(), Some(ModelInUse { label: "Opus 5.5".into(), effort: "high".into() }));
        assert_eq!(c.take_model(), None, "unchanged since");
        // A `/model` answer comes before the next reply; an `/effort` one keeps the model.
        c.push(&line("user", serde_json::json!({"type": "user", "message": {"content": "<local-command-stdout>Set model to Sonnet 5.5 and saved as your default</local-command-stdout>"}})));
        assert_eq!(c.take_model().unwrap().label, "Sonnet 5.5");
        // As `set_model` in a headless session writes it.
        c.push(&line("user", serde_json::json!({"type": "user", "message": {"content": "<local-command-stdout>Set model to `haiku (claude-haiku-5-5)`</local-command-stdout>"}})));
        assert_eq!(c.take_model().unwrap().label, "Haiku 5.5");
        c.push(&line("user", serde_json::json!({"type": "user", "message": {"content": "<local-command-stdout>Set model to Sonnet 5.5 and saved as your default</local-command-stdout>"}})));
        c.take_model();
        c.push(&line("system", serde_json::json!({"type": "system", "content": "<local-command-stdout>Set effort level to low: this session only</local-command-stdout>"})));
        assert_eq!(c.take_model(), Some(ModelInUse { label: "Sonnet 5.5".into(), effort: "low".into() }));
        // Another session's words quoted in a tool's result are not this one's switch.
        let quoted = "<local-command-stdout>Set model to Opus 5.5 and saved as your default</local-command-stdout>";
        let result = serde_json::json!([{"type": "tool_result", "tool_use_id": "t", "content": quoted}]);
        c.push(&line("user", serde_json::json!({"type": "user", "message": {"content": result}})));
        assert_eq!(c.take_model(), None);
        // A synthetic reply (an error) names no model.
        c.push(&line(
            "assistant",
            serde_json::json!({"type": "assistant", "message": {"model": "<synthetic>", "content": []}}),
        ));
        assert_eq!(c.take_model(), None);
    }

    #[test]
    fn the_nodes_queue_report_is_the_whole_queue() {
        let mut c = Conversation::default();
        let report = |items: serde_json::Value| Event {
            payload_json: serde_json::json!({ "items": items }).to_string(),
            ..event(EventSource::Daemon, "queue", serde_json::json!({}))
        };
        assert!(c.push(&report(serde_json::json!([{"id": "q1", "text": "then this", "time_ms": 5}]))).is_empty());
        assert_eq!(c.take_queue(), Some(vec![QueuedPrompt { id: "q1".into(), text: "then this".into(), time_ms: 5 }]));
        assert_eq!(c.take_queue(), None);
        c.push(&report(serde_json::json!([])));
        assert_eq!(c.take_queue(), Some(vec![]));
    }

    #[test]
    fn hooks_and_bookkeeping_show_only_where_they_add_something() {
        let pre = event(EventSource::Hook, "PreToolUse", serde_json::json!({"tool_name": "Bash"}));
        assert!(shown(pre).is_empty());
        let note = event(
            EventSource::Hook,
            "Notification",
            serde_json::json!({"message": "Claude needs your permission to use Bash", "notification_type": "permission_prompt"}),
        );
        assert!(shown(note).is_empty());
        let auth = event(
            EventSource::Hook,
            "Notification",
            serde_json::json!({"message": "Logged in", "notification_type": "auth_success"}),
        );
        assert_eq!(shown(auth)[0].0, Role::System);
        let usage = event(EventSource::Daemon, "usage", serde_json::json!({}));
        assert!(shown(usage).is_empty());
        let interrupted = event(EventSource::Daemon, "interrupted", serde_json::json!({}));
        assert_eq!(shown(interrupted), [(Role::Daemon, "Interrupted".into())]);
        let duration =
            event(EventSource::Transcript, "system", serde_json::json!({"subtype": "turn_duration", "durationMs": 5}));
        assert!(shown(duration).is_empty());
        let slash = event(
            EventSource::Transcript,
            "system",
            serde_json::json!({"subtype": "local_command", "content": "<command-name>/context</command-name>\n<command-args></command-args>"}),
        );
        assert_eq!(shown(slash), [(Role::System, "/context".into())]);
        let compact = event(
            EventSource::Transcript,
            "system",
            serde_json::json!({"subtype": "compact_boundary", "content": "Conversation compacted"}),
        );
        assert_eq!(shown(compact), [(Role::System, "Conversation compacted".into())]);
        // The summary after it is Claude Code's, not a prompt (EXP-20261128-rjdjkt).
        let summary = event(
            EventSource::Transcript,
            "user",
            serde_json::json!({"isCompactSummary": true, "isVisibleInTranscriptOnly": true,
                               "message": {"role": "user", "content": "This session is being continued from a previous conversation.\n"}}),
        );
        assert_eq!(
            shown(summary),
            [(Role::Compaction, "This session is being continued from a previous conversation.".into())]
        );
        let away = event(
            EventSource::Transcript,
            "system",
            serde_json::json!({"subtype": "away_summary", "content": "Planning…"}),
        );
        assert!(shown(away).is_empty());
    }
}
