//! `conversation.rs`'s parsing as facts (section 3.2 of the plan). What is below the line is that file's
//! helpers, word for word but for two roles' names, as they would move with it.

use serde_json::Value;

use crate::fact::{Item, Kind, Role, Status, Tool};

const RESULT_CHARS: usize = 4000;
const THINKING_CHARS: usize = 2000;
const DETAIL_CHARS: usize = 4000;
const EDIT_CHARS: usize = 200_000;
const HEADLINE_CHARS: usize = 4000;

/// When Claude Code wrote a line, by its own `timestamp`.
pub fn written(v: &Value) -> Option<i64> {
    let t: jiff::Timestamp = v["timestamp"].as_str()?.parse().ok()?;
    Some(t.as_millisecond())
}

fn kind_of(name: &str) -> Kind {
    match name {
        "Bash" => Kind::Shell,
        "Read" => Kind::Read,
        "Edit" | "NotebookEdit" => Kind::Edit,
        "Write" => Kind::Write,
        "Glob" | "Grep" => Kind::Search,
        "WebFetch" | "WebSearch" => Kind::Fetch,
        "Agent" | "Task" => Kind::Agent,
        "TodoWrite" => Kind::Todo,
        "AskUserQuestion" => Kind::Ask,
        _ => Kind::Other,
    }
}

struct Out<'a> {
    uuid: &'a str,
    parent: String,
    items: Vec<Item>,
}

impl Out<'_> {
    /// An item whose id is its line's and its place in it.
    fn say(&mut self, role: Role, text: String) {
        let id = format!("{}#{}", self.uuid, self.items.len());
        self.items.push(Item { id, role: role.into(), text, tool: None, parent: self.parent.clone() });
    }

    /// A tool call or its result: one item, as both name the call.
    fn tool(&mut self, id: &Value, tool: Tool) {
        let role = Role::Tool.into();
        self.items.push(Item {
            id: text(id),
            role,
            text: String::new(),
            tool: Some(tool),
            parent: self.parent.clone(),
        });
    }
}

/// The items a transcript line holds, in its order.
pub fn items(kind: &str, uuid: &str, v: &Value) -> Vec<Item> {
    // A subagent's lines name the agent; the call that started it names the agent in its result.
    let side = v["isSidechain"] == true;
    let parent = if side { format!("agent:{}", v["agentId"].as_str().unwrap_or_default()) } else { String::new() };
    let mut out = Out { uuid, parent, items: Vec::new() };
    let content = &v["message"]["content"];
    match kind {
        "user" if v["isCompactSummary"] == true => {
            let summary = match content {
                Value::String(s) => s.clone(),
                Value::Array(blocks) => blocks.iter().map(|b| text(&b["text"])).collect::<Vec<_>>().join("\n\n"),
                _ => String::new(),
            };
            out.say(Role::Summary, summary.trim().to_string());
        }
        "user" => {
            let meta = v["isMeta"] == true;
            if let Value::String(s) = content
                && let Some((role, t)) = user_text(s, meta)
            {
                out.say(role, t);
            }
            for b in content.as_array().into_iter().flatten() {
                match b["type"].as_str() {
                    Some("text") => {
                        if let Some((role, t)) = user_text(&text(&b["text"]), meta) {
                            out.say(role, t);
                        }
                    }
                    Some("tool_result") => {
                        let status = if b["is_error"] == true { Status::Failed } else { Status::Ok }.into();
                        let output = Some(clip(&result_text(&b["content"]), RESULT_CHARS));
                        let diff = changed_files(&v["toolUseResult"]);
                        out.tool(&b["tool_use_id"], Tool { status, output, diff, ..Default::default() });
                    }
                    _ => {}
                }
            }
        }
        "assistant" => {
            for b in content.as_array().into_iter().flatten() {
                match b["type"].as_str() {
                    Some("text") if !text(&b["text"]).trim().is_empty() => out.say(Role::Assistant, text(&b["text"])),
                    Some("thinking") if !text(&b["thinking"]).trim().is_empty() => {
                        out.say(Role::Thinking, clip(text(&b["thinking"]).trim(), THINKING_CHARS))
                    }
                    Some("tool_use") => {
                        let (name, input, detail) = tool_use(b);
                        let kind = kind_of(b["name"].as_str().unwrap_or_default()).into();
                        out.tool(&b["id"], Tool { kind, name, input, detail, ..Default::default() });
                    }
                    _ => {}
                }
            }
        }
        "system" => {
            let content = v["content"].as_str().unwrap_or_default();
            match v["subtype"].as_str().unwrap_or_default() {
                "local_command" => slash_command(content).into_iter().for_each(|t| out.say(Role::Notice, t)),
                "compact_boundary" => out.say(Role::Notice, "Conversation compacted".into()),
                "away_summary" => {}
                _ if !content.is_empty() => out.say(Role::Notice, content.to_string()),
                _ => {}
            }
        }
        _ => {}
    }
    out.items
}

// ---- conversation.rs's own

fn user_text(s: &str, meta: bool) -> Option<(Role, String)> {
    const PEER: &str = "Another Claude session sent a message:\n";
    if let Some(rest) = s.strip_prefix(PEER) {
        // A prompt sent over the messaging socket (ADR-0014), followed by a paragraph of
        // advice to the model; the person reads only what they sent.
        let sent = rest.split("\n\nThis came from another Claude session").next().unwrap_or(rest).trim_end();
        return Some((Role::User, sent.to_string()));
    }
    if meta {
        // Skill bodies, hook output and other text injected for the model.
        return None;
    }
    let t = s.trim_start();
    if let Some(inner) = tagged(t, "task-notification") {
        let summary = tagged(inner, "summary").map(str::trim).filter(|x| !x.is_empty());
        return Some((
            Role::Notice,
            match summary {
                Some(x) => format!("Background task: {x}"),
                None => "A background task finished".into(),
            },
        ));
    }
    if t.starts_with("<command-name>") {
        return slash_command(t).map(|c| (Role::Notice, c));
    }
    // A command that prompts the model (a plugin's or the person's own, such as
    // `/yajna:project <brief>`) is written message first: it is what the person typed.
    if t.starts_with("<command-message>") {
        return slash_command(t).map(|c| (Role::User, c));
    }
    if let Some(inner) = tagged(t, "local-command-stdout") {
        let shown = strip_ansi(inner.trim());
        return (!shown.is_empty() && shown != "(no content)").then(|| (Role::Output, clip(&shown, RESULT_CHARS)));
    }
    if t.starts_with("<local-command-caveat>") || t.starts_with("<system-reminder>") {
        return None;
    }
    if let Some(cmd) = tagged(t, "bash-input") {
        return Some((Role::User, format!("! {}", cmd.trim())));
    }
    if t.starts_with("<bash-stdout>") {
        let out = tagged(t, "bash-stdout").unwrap_or_default().trim();
        let err = tagged(t, "bash-stderr").unwrap_or_default().trim();
        let shown = [out, err].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n");
        return (!shown.is_empty()).then(|| (Role::Output, clip(&shown, RESULT_CHARS)));
    }
    if t.starts_with("[Request interrupted by user") {
        return Some((Role::Notice, "Interrupted".into()));
    }
    // Reminders can be appended to what was typed; the person's words stay.
    let own = without_tagged(s, "system-reminder");
    let own = own.trim();
    (!own.is_empty()).then(|| (Role::User, own.to_string()))
}

fn slash_command(s: &str) -> Option<String> {
    let name = tagged(s, "command-name")?.trim();
    let args = tagged(s, "command-args").map(str::trim).unwrap_or_default();
    Some(if args.is_empty() { name.to_string() } else { format!("{name} {args}") })
}

fn tagged<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = s.find(&open)? + open.len();
    let end = s[start..].find(&close).map(|i| start + i).unwrap_or(s.len());
    Some(&s[start..end])
}

fn without_tagged(s: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(&open) {
        out.push_str(&rest[..i]);
        rest = match rest[i..].find(&close) {
            Some(j) => &rest[i + j + close.len()..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&n) = chars.peek() {
                    chars.next();
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn tool_use(block: &Value) -> (String, String, Option<String>) {
    let full = block["name"].as_str().unwrap_or("tool");
    // MCP tools are `mcp__<server>__<tool>`; the tool's own name is enough.
    let name = full.rsplit("__").next().unwrap_or(full).to_string();
    let input = &block["input"];
    let s = |k: &str| input[k].as_str().map(str::to_string);
    let (headline, detail) = match full {
        // A command of several lines (a heredoc, a script) is shown whole: it is often the
        // file being written, which the terminal shows and the first line hides.
        "Bash" => {
            let command = s("command").unwrap_or_default();
            let detail =
                if command.trim().contains('\n') { Some(command.trim_end().to_string()) } else { s("description") };
            (Some(command), detail)
        }
        "Edit" => {
            (s("file_path"), Some(diff(&s("old_string").unwrap_or_default(), &s("new_string").unwrap_or_default())))
        }
        "Write" | "NotebookEdit" => (s("file_path"), s("content").or_else(|| s("new_source")).map(|c| diff("", &c))),
        "Read" => (s("file_path"), None),
        "Glob" | "Grep" => (
            s("pattern").map(|p| match s("path") {
                Some(path) => format!("{p} in {path}"),
                None => p,
            }),
            None,
        ),
        "WebFetch" => (s("url"), s("prompt")),
        "WebSearch" => (s("query"), None),
        "Agent" => (s("description"), s("prompt")),
        // Its questions as asked (phase PHS-20261214-rk9bm8 items 25 and 26), `{"questions":
        // [...]}` for `lists::questions_of`: clients draw them with their options, and the TUI
        // answers one still open from them.
        "AskUserQuestion" => (
            input["questions"][0]["question"].as_str().map(str::to_string),
            input["questions"].is_array().then(|| serde_json::json!({ "questions": input["questions"] }).to_string()),
        ),
        "Skill" => (s("skill"), s("args")),
        "SendMessage" => (s("summary").or_else(|| s("message")), s("message")),
        "TodoWrite" => {
            let todos = input["todos"].as_array().map(|t| t.len()).unwrap_or(0);
            let list = input["todos"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| {
                    let mark = match t["status"].as_str() {
                        Some("completed") => "[x]",
                        Some("in_progress") => "[~]",
                        _ => "[ ]",
                    };
                    t["content"].as_str().map(|c| format!("{mark} {c}"))
                })
                .collect::<Vec<_>>()
                .join("\n");
            (Some(format!("{todos} todos")), Some(list))
        }
        _ => {
            // Any other tool: its first string input, the rest as detail.
            let first = ["command", "file_path", "url", "pattern", "query", "description", "prompt", "task_id"]
                .iter()
                .find_map(|k| s(k))
                .or_else(|| input.as_object().into_iter().flatten().find_map(|(_, v)| v.as_str().map(str::to_string)));
            let detail = match input {
                Value::Object(m) if m.len() > 1 => serde_json::to_string_pretty(input).ok(),
                _ => None,
            };
            (first, detail)
        }
    };
    let headline =
        headline.map(|h| clip(h.lines().next().unwrap_or_default().trim(), HEADLINE_CHARS)).unwrap_or_default();
    let keep = match full {
        "Bash" | "Edit" | "Write" | "NotebookEdit" => EDIT_CHARS,
        _ => DETAIL_CHARS,
    };
    let detail = detail.map(|d| clip(&d, keep)).filter(|d| !d.trim().is_empty());
    (name, headline, detail)
}

fn diff(old: &str, new: &str) -> String {
    let mut out = Vec::new();
    for l in old.trim_end().lines() {
        out.push(format!("- {l}"));
    }
    for l in new.trim_end().lines() {
        out.push(format!("+ {l}"));
    }
    out.join("\n")
}

fn changed_files(result: &Value) -> Option<String> {
    let mut out = String::new();
    if let Some(files) = result["bashEditDiff"]["files"].as_array() {
        for f in files {
            push_file(&mut out, f["filePath"].as_str().unwrap_or("?"), &f["hunks"]);
        }
        if let Some(more) = result["bashEditDiff"]["moreFiles"].as_u64().filter(|m| *m > 0) {
            out.push_str(&format!("… {more} more files\n"));
        }
    } else if result["structuredPatch"].is_array() {
        push_file(&mut out, result["filePath"].as_str().unwrap_or("?"), &result["structuredPatch"]);
    }
    let out = out.trim_end();
    (!out.is_empty()).then(|| clip(out, EDIT_CHARS))
}

fn push_file(out: &mut String, path: &str, hunks: &Value) {
    let hunks = hunks.as_array().into_iter().flatten().collect::<Vec<_>>();
    if hunks.is_empty() {
        return;
    }
    out.push_str(&format!("=== {path}\n"));
    for h in hunks {
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            h["oldStart"].as_u64().unwrap_or(0),
            h["oldLines"].as_u64().unwrap_or(0),
            h["newStart"].as_u64().unwrap_or(0),
            h["newLines"].as_u64().unwrap_or(0)
        ));
        for l in h["lines"].as_array().into_iter().flatten() {
            out.push_str(l.as_str().unwrap_or_default());
            out.push('\n');
        }
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| match p["type"].as_str() {
                Some("text") => p["text"].as_str().map(str::to_string),
                Some("image") => Some("[image]".to_string()),
                Some("tool_reference") => p["tool_name"].as_str().map(|n| format!("[tool {n} loaded]")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}
