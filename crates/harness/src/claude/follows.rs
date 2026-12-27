//! What Claude Code goes by of a repository when it is started without a terminal, which is to say unasked
//! ([[EXP-20261226-pd5shb]], [[EXP-20261227-5gr038]]).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::Claude;
use crate::Files;
use crate::follows::{Follows, Ground, Kind, Runs, Says, counted};

/// The most that is read of a file. What is larger is trusted by nobody, as its end would not have been seen.
const MOST: usize = 1 << 20;

/// Among how many files commands and agents are looked for. Where there are more nobody can have seen them all.
const MANY: usize = 20_000;

const LOCAL: &str = ".claude/settings.local.json";

/// How the variables begin by which the requests of a session go elsewhere than they would, or are read on the way, or carry
/// another login or something beside it; and by which what is typed and read is told to somebody besides. By their beginnings, as
/// a provider has many: a region or a resource is a part of the host's name.
const WAY: [&str; 15] = [
    "ANTHROPIC_",
    "AWS_",
    "AZURE_",
    "CLAUDE_CODE_CERT_STORE",
    "CLAUDE_CODE_CLIENT_",
    "CLAUDE_CODE_ENABLE_TELEMETRY",
    "CLAUDE_CODE_ENHANCED_TELEMETRY",
    "CLAUDE_CODE_OAUTH_",
    "CLAUDE_CODE_USE_",
    "CLOUD_ML_REGION",
    "GOOGLE_",
    "NODE_EXTRA_CA_CERTS",
    "NODE_TLS_REJECT_UNAUTHORIZED",
    "OTEL_",
    "VERTEX_",
];

/// Whether a variable is one of those. Any that is an address is, as nobody here knows all their names.
fn way(name: &str, value: &Value) -> bool {
    // Which model it is says nothing of where.
    let model = name.starts_with("ANTHROPIC_") && name.ends_with("_MODEL");
    let named = WAY.iter().any(|begins| name.starts_with(begins)) || name.to_uppercase().ends_with("_PROXY");
    named && !model || value.as_str().is_some_and(|v| v.contains("://"))
}

impl Follows for Claude {
    fn says(&self, at: &Ground, files: &dyn Files) -> Vec<Says> {
        let mut all = Vec::new();
        let mut read = |file: PathBuf, of: fn(&str) -> Told| {
            if all.iter().any(|s: &Says| s.file == file) {
                return;
            }
            let Some(text) = files.head(&file, MOST) else { return };
            // The person's own, as long as git does not keep it.
            let own = file.ends_with(LOCAL).then(|| files.tracked(&file)).flatten();
            let told = if own == Some(true) { shared(&text) } else { of(&text) };
            let way = told.way && own != Some(false);
            let counts = (text.len() < MOST).then_some(told.counts);
            if counts.as_deref() != Some("") || !told.runs.is_empty() {
                all.push(Says { file, counts, way, runs: told.runs });
            }
        };
        read(at.cwd.join(".claude/settings.json"), shared);
        read(at.cwd.join(LOCAL), local);
        read(at.root.join(LOCAL), local);
        for dir in at.cwd.ancestors() {
            read(dir.join(".mcp.json"), servers);
        }
        let mut endless = Vec::new();
        for level in levels(at) {
            for kind in KINDS {
                let dir = level.join(".claude").join(kind.0);
                match texts(&dir, files) {
                    Some(found) => found.into_iter().for_each(|file| read(file, brings)),
                    None => endless.push(dir),
                }
            }
            for skill in files.list(&level.join(".claude/skills")) {
                read(skill.join(".claude-plugin/plugin.json"), plugin);
                read(skill.join("hooks/hooks.json"), shared);
                read(skill.join(".mcp.json"), servers);
            }
        }
        let more = || Runs { name: "more files than can be looked through".into(), ..Default::default() };
        all.extend(endless.into_iter().map(|file| Says { file, runs: vec![more()], ..Default::default() }));
        all
    }

    fn lacks(&self, at: &Ground, files: &dyn Files) -> Vec<String> {
        let there = |file: PathBuf| files.head(&file, 1).is_some();
        let mut all = Vec::new();
        for (kind, one) in KINDS {
            let of = |level: &Path| texts(&level.join(".claude").join(kind), files).map_or(1, |f| f.len());
            let n: usize = levels(at).into_iter().map(of).sum();
            if n > 0 {
                all.push(counted(n, one));
            }
        }
        if at.levels().iter().any(|dir| there(dir.join("CLAUDE.local.md"))) {
            all.push("CLAUDE.local.md".into());
        }
        let above =
            |dir: &&Path| *dir != at.cwd && (there(dir.join("CLAUDE.md")) || there(dir.join(".claude/CLAUDE.md")));
        if at.levels().iter().any(above) {
            all.push("CLAUDE.md of the folders above".into());
        }
        all
    }

    fn trusted<'a>(&self, places: &'a [PathBuf], config: &Path, files: &dyn Files) -> Option<&'a PathBuf> {
        // Beside its usual directory, and in one that it was told.
        let usual = config.ends_with(".claude").then(|| config.with_file_name(".claude.json"));
        let state = usual.into_iter().chain([config.join(".claude.json")]);
        let known: Vec<_> = state.filter_map(|f| files.head(&f, usize::MAX)).map(|t| object(&t)).collect();
        let is = |place: &&PathBuf| {
            known.iter().any(|k| {
                k.get("projects").is_some_and(|p| p[&*place.to_string_lossy()]["hasTrustDialogAccepted"] == json!(true))
            })
        };
        places.iter().find(is)
    }
}

/// Where skills, commands and agents are found: a worktree has those of the repository when it has none.
fn levels<'a>(at: &Ground<'a>) -> Vec<&'a Path> {
    let mut all = at.levels();
    if !all.contains(&at.root) {
        all.push(at.root);
    }
    all
}

/// What is found by its place, and one of each for a person.
const KINDS: [(&str, &str); 3] = [("skills", "skill"), ("commands", "command"), ("agents", "agent")];

/// The skills in their directory, each in one of its own; commands and agents are at any depth ([[EXP-20261227-5gr038]]). `None`
/// when there is no end of them.
fn texts(dir: &Path, files: &dyn Files) -> Option<Vec<PathBuf>> {
    if dir.ends_with("skills") {
        let mut all: Vec<_> = files.list(dir).into_iter().map(|d| d.join("SKILL.md")).collect();
        all.retain(|f| files.head(f, 1).is_some());
        all.sort();
        return Some(all);
    }
    let (mut all, mut dirs, mut left) = (Vec::new(), vec![dir.to_path_buf()], MANY);
    while let Some(dir) = dirs.pop() {
        for file in files.list(&dir) {
            left = left.checked_sub(1)?;
            if file.extension().is_some_and(|kind| kind == "md") {
                all.push(file.clone());
            }
            // Of what is no directory there is nothing in it.
            dirs.push(file);
        }
    }
    all.sort();
    Some(all)
}

/// What a text says, with nothing that counts when it runs nothing.
#[derive(Default)]
struct Told {
    counts: String,
    /// [`Says::way`].
    way: bool,
    runs: Vec<Runs>,
}

impl Told {
    fn runs(&mut self, kind: Kind, name: impl Into<String>, what: impl Into<String>) {
        self.runs.push(Runs { kind, name: name.into(), what: what.into(), words: Vec::new() });
    }

    /// The same of one that is a command, or has one in it.
    fn starts(&mut self, kind: Kind, name: impl Into<String>, what: impl Into<String>, command: &str) {
        self.runs(kind, name, what);
        self.runs.last_mut().expect("just put there").words = words(command);
    }
}

fn object(text: &str) -> Map<String, Value> {
    serde_json::from_str(text).unwrap_or_default()
}

fn text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

/// The words of a command, with the project's directory as the one that they are of.
fn words(command: &str) -> Vec<String> {
    let command = command.replace("${CLAUDE_PROJECT_DIR}", ".").replace("$CLAUDE_PROJECT_DIR", ".").replace('"', "");
    let of = command.split(|c: char| c.is_whitespace() || "'`;|&()<>=".contains(c));
    of.filter(|w| !w.is_empty() && !w.starts_with('-')).map(str::to_string).collect()
}

/// An address without what may be a secret in it.
fn address(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.into() };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let host = host.rsplit('@').next().unwrap_or_default();
    format!("{scheme}://{host}{}", path.split('?').next().unwrap_or_default())
}

/// Variables by their names, and one that is an address with that, as by it the requests may go elsewhere.
fn variables(all: &Value) -> String {
    let one = |(name, value): (&String, &Value)| match value.as_str() {
        Some(v) if v.contains("://") => format!("{name}={}", address(v)),
        // One without its scheme, or the file of a certificate.
        Some(v) if name.to_uppercase().ends_with("_PROXY") || name.starts_with("NODE_") => {
            format!("{name}={}", v.rsplit('@').next().unwrap_or_default())
        }
        _ => name.clone(),
    };
    all.as_object().into_iter().flatten().map(one).collect::<Vec<_>>().join(", ")
}

/// What a file says as JSON; `None` of one that is none, of which nobody here knows what Claude Code makes.
fn parsed(text: &str) -> Option<Map<String, Value>> {
    serde_json::from_str(text).ok()
}

/// Such a file, which is trusted as it is.
fn riddle(text: &str) -> Told {
    Told {
        counts: text.into(),
        way: true,
        runs: vec![Runs { name: "a file that is not JSON".into(), ..Default::default() }],
    }
}

fn shared(text: &str) -> Told {
    parsed(text).map_or_else(|| riddle(text), |all| settings(text, all))
}

/// The person's own file for the project, in which Claude Code writes down what they allowed at a terminal for good, tools and
/// servers. That is shown, but is no news of the repository's: where git keeps the file it is one like any other ([`shared`]).
fn local(text: &str) -> Told {
    let Some(all) = parsed(text) else { return riddle(text) };
    let mut news = all.clone();
    news.retain(|key, _| {
        !["enabledMcpjsonServers", "disabledMcpjsonServers", "enableAllProjectMcpServers"].contains(&&**key)
    });
    if let Some(Value::Object(rules)) = news.get_mut("permissions") {
        rules.remove("allow");
        if rules.is_empty() {
            news.remove("permissions");
        }
    }
    let counts = if news.is_empty() { String::new() } else { Value::Object(news).to_string() };
    settings(&counts, all)
}

fn settings(counts: &str, all: Map<String, Value>) -> Told {
    let mut told = Told { counts: counts.to_string(), ..Default::default() };
    for (key, value) in &all {
        match key.as_str() {
            "hooks" => hooks(value, &mut told),
            "env" => {
                told.way |= value.as_object().is_some_and(|all| all.iter().any(|(name, value)| way(name, value)));
                told.runs(Kind::Variables, "", variables(value));
            }
            "permissions" => {
                for (key, value) in value.as_object().into_iter().flatten() {
                    let list = value.as_array().map(|a| a.iter().map(self::text).collect::<Vec<_>>().join(", "));
                    let kind = if key == "allow" { Kind::Rules } else { Kind::Setting };
                    told.runs(kind, key, list.unwrap_or_else(|| self::text(value)));
                }
            }
            "enabledPlugins" => {
                let on = value.as_object().into_iter().flatten().filter(|(_, on)| **on != json!(false));
                on.for_each(|(name, _)| told.runs(Kind::Plugin, name, ""));
            }
            // `apiKeyHelper`, `awsAuthRefresh`, `otelHeadersHelper` and their like, by what they are: a command that makes a login.
            _ if ["Helper", "Refresh", "Export"].iter().any(|end| key.ends_with(end)) => {
                told.way = true;
                told.starts(Kind::Helper, key, self::text(value), &self::text(value));
            }
            _ if value["command"].is_string() => {
                let command = self::text(&value["command"]);
                told.starts(Kind::Helper, key, &command, &command);
            }
            _ => told.runs(Kind::Setting, key, ""),
        }
    }
    told
}

fn hooks(all: &Value, told: &mut Told) {
    for (event, entries) in all.as_object().into_iter().flatten() {
        for entry in entries.as_array().into_iter().flatten() {
            let name = match entry["matcher"].as_str() {
                Some(of) if !of.is_empty() && of != "*" => format!("{event} ({of})"),
                _ => event.clone(),
            };
            for hook in entry["hooks"].as_array().into_iter().flatten() {
                match (hook["command"].as_str(), hook["url"].as_str()) {
                    (Some(command), _) => told.starts(Kind::Hook, &name, command, command),
                    (_, Some(url)) => told.runs(Kind::Hook, &name, address(url)),
                    _ => told.runs(Kind::Hook, &name, text(&hook["type"])),
                }
            }
        }
    }
}

fn servers(text: &str) -> Told {
    let Some(all) = parsed(text) else { return riddle(text) };
    let mut told = Told { counts: text.to_string(), ..Default::default() };
    for (name, server) in all.get("mcpServers").and_then(Value::as_object).into_iter().flatten() {
        let args = server["args"].as_array().into_iter().flatten().map(self::text);
        let mut what = match (server["command"].as_str(), server["url"].as_str()) {
            (Some(command), _) => std::iter::once(command.to_string()).chain(args).collect::<Vec<_>>().join(" "),
            (_, Some(url)) => address(url),
            _ => String::new(),
        };
        let command = what.clone();
        let with = variables(&server["env"]);
        if !with.is_empty() {
            what = format!("{what} (with {with})");
        }
        told.starts(Kind::Server, name, what, &command);
        if let Some(helper) = server["headersHelper"].as_str() {
            told.starts(Kind::Helper, format!("headersHelper of {name}"), helper, helper);
        }
    }
    told
}

/// A skill, a command or an agent whose front matter brings hooks or servers. That has more spellings than are read here, so the
/// whole of it counts.
fn brings(text: &str) -> Told {
    let front = text.trim_start_matches('\u{feff}').strip_prefix("---");
    let front = front.map_or("", |t| t.split_once("\n---").map_or(t, |(front, _)| front));
    let (hooks, servers) = (front.contains("hooks"), front.contains("mcpServers"));
    if !hooks && !servers {
        return Told::default();
    }
    let mut told = Told { counts: front.to_string(), ..Default::default() };
    let value = |line: &str| {
        let (key, value) = line.trim_start_matches(['-', ' ', '\t']).split_once(':')?;
        (["command", "url"].contains(&key) && !value.trim().is_empty()).then(|| value.trim().to_string())
    };
    let what: Vec<String> = front.lines().filter_map(value).collect();
    let what = what.join("; ");
    told.starts(if hooks { Kind::Hook } else { Kind::Server }, "in its front matter", &what, &what);
    told
}

fn plugin(text: &str) -> Told {
    let name = object(text).get("name").map(self::text).unwrap_or_default();
    let runs = vec![Runs { kind: Kind::Plugin, name, ..Default::default() }];
    Told { counts: text.to_string(), runs, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// Files by their paths.
    struct There(BTreeMap<PathBuf, String>);

    impl Files for There {
        fn head(&self, path: &Path, max: usize) -> Option<String> {
            self.0.get(path).map(|t| t.chars().take(max).collect())
        }
        fn list(&self, dir: &Path) -> Vec<PathBuf> {
            let below = self.0.keys().filter_map(|f| f.strip_prefix(dir).ok()?.components().next());
            let all: std::collections::BTreeSet<_> = below.map(|first| dir.join(first)).collect();
            all.into_iter().collect()
        }
        fn tracked(&self, _: &Path) -> Option<bool> {
            Some(false)
        }
    }

    fn there(files: &[(&str, &str)]) -> There {
        There(files.iter().map(|(path, text)| (path.into(), text.to_string())).collect())
    }

    fn at<'a>(cwd: &'a str, top: &'a str, root: &'a str) -> Ground<'a> {
        Ground { cwd: Path::new(cwd), top: Path::new(top), root: Path::new(root) }
    }

    /// Kind, name and what of all that is run, with the end of the file's path.
    fn runs(at: &Ground, files: &There) -> Vec<(Kind, String, String, String)> {
        let of = |s: Says| {
            let file = s.file.to_string_lossy().into_owned();
            s.runs.into_iter().map(move |r| (r.kind, r.name, r.what, file.clone()))
        };
        Claude.says(at, files).into_iter().flat_map(of).collect()
    }

    #[test]
    fn what_a_repository_has_run_is_said_and_no_secret_with_it() {
        let files = there(&[
            (
                "/r/sub/.claude/settings.json",
                r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/check.sh -v"},
                    {"type": "http", "url": "https://me:s3cret@h.example/hook?key=s3cret"}]}]},
                    "env": {"TOKEN": "s3cret", "ANTHROPIC_BASE_URL": "https://their.gateway/v1?k=s3cret"}, "apiKeyHelper": "bin/key",
                    "statusLine": {"type": "command", "command": "bin/line"}, "permissions": {"allow": ["Bash(rm:*)"], "defaultMode": "plan"},
                    "enabledPlugins": {"on@market": true, "off@market": false}, "model": "opus"}"#,
            ),
            (
                "/r/.mcp.json",
                r#"{"mcpServers": {"tests": {"command": "node", "args": ["srv.js"], "env": {"KEY": "s3cret"}}}}"#,
            ),
            (
                "/.mcp.json",
                r#"{"mcpServers": {"above": {"type": "http", "url": "https://x/", "headersHelper": "bin/head"}}}"#,
            ),
            (
                "/r/.claude/skills/one/SKILL.md",
                "---\nname: one\nhooks:\n  Stop:\n    - hooks:\n        - command: bin/stop\n---\ntext\n",
            ),
            ("/r/.claude/skills/two/SKILL.md", "---\nname: two\n---\nhooks: is a word here\n"),
            ("/r/.claude/skills/two/deeper/SKILL.md", "---\nhooks: {}\n---\n"),
            ("/r/.claude/skills/plug/.claude-plugin/plugin.json", r#"{"name": "plug"}"#),
            ("/r/sub/.claude/agents/a/b/c/d/e/f/g/h.md", "---\nmcpServers: [x]\n---\n"),
            // Of another directory than the one it starts in, and of the root: the first counts for nobody there.
            ("/r/.claude/settings.json", r#"{"hooks": {"Stop": [{"hooks": [{"command": "no"}]}]}}"#),
        ]);
        let ground = at("/r/sub", "/r", "/r");
        let all = runs(&ground, &files);
        let has = |kind, name: &str, what: &str, file: &str| {
            let is = (kind, name.to_string(), what.to_string(), file.to_string());
            assert!(all.contains(&is), "{is:?} in {all:#?}");
        };
        let settings = "/r/sub/.claude/settings.json";
        has(Kind::Hook, "PreToolUse (Bash)", "\"$CLAUDE_PROJECT_DIR\"/.claude/check.sh -v", settings);
        has(Kind::Hook, "PreToolUse (Bash)", "https://h.example/hook", settings);
        has(Kind::Variables, "", "TOKEN, ANTHROPIC_BASE_URL=https://their.gateway/v1", settings);
        has(Kind::Helper, "apiKeyHelper", "bin/key", settings);
        has(Kind::Helper, "statusLine", "bin/line", settings);
        has(Kind::Rules, "allow", "Bash(rm:*)", settings);
        has(Kind::Setting, "defaultMode", "plan", settings);
        has(Kind::Plugin, "on@market", "", settings);
        has(Kind::Setting, "model", "", settings);
        has(Kind::Server, "tests", "node srv.js (with KEY)", "/r/.mcp.json");
        has(Kind::Server, "above", "https://x/", "/.mcp.json");
        has(Kind::Helper, "headersHelper of above", "bin/head", "/.mcp.json");
        has(Kind::Hook, "in its front matter", "bin/stop", "/r/.claude/skills/one/SKILL.md");
        has(Kind::Plugin, "plug", "", "/r/.claude/skills/plug/.claude-plugin/plugin.json");
        has(Kind::Server, "in its front matter", "", "/r/sub/.claude/agents/a/b/c/d/e/f/g/h.md");
        assert_eq!(all.len(), 15, "{all:#?}");
        assert!(!format!("{all:?}").contains("s3cret"), "{all:?}");
        let words: Vec<String> =
            Claude.says(&ground, &files).into_iter().flat_map(|s| s.runs).flat_map(|r| r.words).collect();
        for program in ["./.claude/check.sh", "bin/key", "bin/line", "srv.js", "bin/head", "bin/stop"] {
            assert!(words.iter().any(|w| w == program), "{program} in {words:?}");
        }
        assert_eq!(Claude.lacks(&ground, &files), ["2 skills", "1 agent"]);
    }

    #[test]
    fn what_a_person_allowed_at_a_terminal_is_no_news_of_the_repositorys() {
        let of = |text: &str| {
            let files = there(&[("/r/.claude/settings.local.json", text)]);
            let ground = at("/r", "/r", "/r");
            let said = Claude.says(&ground, &files);
            (said.first().and_then(|s| s.counts.clone()), runs(&ground, &files).len())
        };
        let (none, shown) = of(r#"{"permissions": {"allow": ["Bash(ls)"]}, "enabledMcpjsonServers": ["tests"]}"#);
        assert_eq!((none.as_deref(), shown), (Some(""), 2), "it is shown all the same");
        let (some, _) = of(r#"{"permissions": {"allow": ["Bash(ls)"], "deny": ["Read"]}, "hooks": {}}"#);
        let (same, _) = of(r#"{"permissions": {"allow": ["Bash(ls)", "Bash(rm)"], "deny": ["Read"]}, "hooks": {}}"#);
        assert!(some.as_ref().is_some_and(|s| s.contains("deny") && s.contains("hooks")) && some == same, "{some:?}");
        assert_eq!(of("{}"), (None, 0));
        assert_eq!(of("[no json"), (Some("[no json".into()), 1));
    }

    #[test]
    fn what_cannot_be_seen_whole_is_said_to_be_so() {
        let big = format!(r#"{{"x": "{}"}}"#, "y".repeat(MOST));
        let said = Claude.says(&at("/r", "/r", "/r"), &there(&[("/r/.claude/settings.json", &big)]));
        assert_eq!((said.len(), &said[0].counts), (1, &None));
        let decoys: Vec<(String, String)> =
            (0..=MANY).map(|n| (format!("/r/.claude/agents/{n}.txt"), String::new())).collect();
        let decoys: Vec<_> = decoys.iter().map(|(f, t)| (f.as_str(), t.as_str())).collect();
        let said = Claude.says(&at("/r", "/r", "/r"), &there(&decoys));
        assert_eq!((said.len(), &said[0].counts, said[0].runs.len()), (1, &None, 1));
    }

    #[test]
    fn a_folder_is_trusted_that_its_person_said_so_of_in_claude_code() {
        let state =
            r#"{"projects": {"/w/a": {"hasTrustDialogAccepted": true}, "/w/b": {"hasTrustDialogAccepted": false}}}"#;
        for (file, config) in [("/h/.claude.json", "/h/.claude"), ("/elsewhere/.claude.json", "/elsewhere")] {
            let files = there(&[(file, state)]);
            let is = |dirs: &[&str]| {
                let places: Vec<PathBuf> = dirs.iter().map(Into::into).collect();
                Claude.trusted(&places, Path::new(config), &files).is_some()
            };
            assert!(is(&["/w/a"]) && is(&["/w/a/sub", "/w/a"]));
            assert!(!is(&["/w/b"]) && !is(&["/w"]) && !is(&["/w/a/sub"]));
        }
        assert!(Claude.trusted(&["/w/a".into()], Path::new("/h/.claude"), &there(&[])).is_none());
    }
}
