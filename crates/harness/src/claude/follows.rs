//! What Claude Code goes by of a repository when it is started without a terminal, which is to say unasked
//! ([[EXP-20261226-pd5shb]], [[EXP-20261227-5gr038]], [[EXP-20261227-b85b7e]]). **What is not known here to run nothing counts**: each
//! version of it brings a file, a key or a spelling that this has never heard of.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value, json};

use super::Claude;
use crate::Files;
use crate::follows::{Counts, Follows, Ground, Kind, Runs, Said, Says, counted};

/// The most that is read of a file whose words are told.
const MOST: usize = 1 << 20;

/// The most words that are looked for in all files, and how much is shown of a setting's value in its line.
const WORDS: usize = 200_000;
const LINE: usize = 2000;

/// The keys of a skill's, a command's or an agent's front matter that were tried and run nothing, and let nothing run unasked.
const HARMLESS: [&str; 13] = [
    "name",
    "description",
    "argument-hint",
    "when_to_use",
    "version",
    "license",
    "author",
    "color",
    "model",
    "effort",
    "tools",
    "user-invocable",
    "disable-model-invocation",
];

/// What nobody but this machine writes and reads, as long as git does not keep it: Claude Code's own lock, a hook's log.
const NOISE: [&str; 6] = ["log", "lock", "pid", "tmp", "jsonl", "DS_Store"];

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
    fn says(&self, at: &Ground, files: &dyn Files) -> Said {
        const MUCH: &str = "more in it than can be looked through";
        let (mut all, mut links, mut said) = (BTreeSet::new(), BTreeSet::new(), Said::default());
        let mut take = |dir: &Path, below: bool| match files.found(dir, ".claude", ".mcp.json", below) {
            Some(found) => {
                all.extend(found.files);
                links.extend(found.links);
            }
            None => said.endless = Some(MUCH),
        };
        // A skill is found wherever a file was read, and by then nobody asks.
        take(at.top, true);
        if at.root != at.top {
            take(at.root, false);
        }
        at.above.iter().for_each(|dir| take(dir, false));
        all.extend(at.top.ancestors().skip(1).map(|dir| dir.join(".mcp.json")));

        let mut gone = BTreeSet::new();
        let (mut skills, mut commands, mut agents, mut left) = (0, 0, 0, WORDS);
        let mut todo: VecDeque<PathBuf> = all.iter().cloned().collect();
        while let Some(file) = todo.pop_front() {
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let parts: Vec<_> = file.iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
            let its = parts.iter().rposition(|p| p == ".claude").map_or(&[][..], |i| &parts[i + 1..]);
            match its {
                [kind, _, file] if kind == "skills" && file == "skill.md" => skills += 1,
                [kind, .., file] if kind == "commands" && file.ends_with(".md") => commands += 1,
                [kind, .., file] if kind == "agents" && file.ends_with(".md") => agents += 1,
                _ => {}
            }
            let ends = |end: &str| name.strip_suffix(end).is_some_and(|n| n.ends_with('.'));
            if NOISE.iter().any(|end| ends(end)) && files.tracked(&file) == Some(false) {
                continue;
            }
            let told: fn(&str) -> Told = match its {
                [_] if name == "settings.json" => shared,
                [_] if name == "settings.local.json" => unsure,
                _ if name == ".mcp.json" => servers,
                _ if name.ends_with(".md") => prose,
                _ if name.ends_with(".json") => data,
                // Nobody here can say what it is.
                _ => {
                    said.files.push(Says { file, counts: Counts::Whole, runs: vec![unknown()], ..Default::default() });
                    continue;
                }
            };
            let Some(text) = files.head(&file, MOST) else { continue };
            if text.len() >= MOST {
                let runs = vec![Runs { name: "a file that is too long to be looked through".into(), ..unknown() }];
                said.files.push(Says { file, counts: Counts::Unseen, runs, ..Default::default() });
                continue;
            }
            // The person's own, as long as git does not keep it.
            let own = (its == ["settings.local.json"]).then(|| files.tracked(&file)).flatten();
            let told = match own {
                Some(true) => shared(&text),
                Some(false) => local(&text, true),
                None => told(&text),
            };
            let words = told.words.len() + told.dirs.len() + told.runs.iter().map(|r| r.words.len()).sum::<usize>();
            let Some(rest) = left.checked_sub(words) else {
                said.endless = Some(MUCH);
                break;
            };
            left = rest;
            // A directory that a setting names, as that of a marketplace, is one more from which something may be run.
            let of = file.ancestors().nth(2);
            for (dir, market) in &told.dirs {
                for dir in [Some(at.cwd), Some(at.top), of].into_iter().flatten().map(|from| lexical(&from.join(dir))) {
                    // Each once: by most ways it is the same.
                    if !gone.insert((dir.clone(), *market)) {
                        continue;
                    }
                    // Of a marketplace all counts, but where it is the whole repository, and of any other only what a pull can
                    // bring: what is built there may be more than can be looked through, and new each time.
                    // `.` in a variable is no more than where a session is.
                    if !market && at.cwd.starts_with(&dir) {
                        continue;
                    }
                    let Some(found) = files.under(&dir, !market || at.cwd.starts_with(&dir)) else {
                        said.endless = Some(MUCH);
                        continue;
                    };
                    links.extend(found.links);
                    todo.extend(found.files.into_iter().filter(|f| all.insert(f.clone())));
                }
            }
            let way = told.way && own != Some(false);
            let counts = if told.counts.is_empty() { Counts::Nothing } else { Counts::Text(told.counts) };
            if counts != Counts::Nothing || !told.runs.is_empty() {
                said.files.push(Says { file, counts, way, runs: told.runs, words: told.words });
            }
        }

        let link = |file| Says { file, counts: Counts::Whole, runs: vec![unknown()], ..Default::default() };
        said.files.extend(links.into_iter().map(link));

        let there = |file: PathBuf| files.head(&file, 1).is_some();
        for (n, one) in [(skills, "skill"), (commands, "command"), (agents, "agent")] {
            if n > 0 {
                said.lacks.push(counted(n, one));
            }
        }
        if at.levels().iter().any(|dir| there(dir.join("CLAUDE.local.md"))) {
            said.lacks.push("CLAUDE.local.md".into());
        }
        let above =
            |dir: &&Path| *dir != at.cwd && (there(dir.join("CLAUDE.md")) || there(dir.join(".claude/CLAUDE.md")));
        if at.levels().iter().any(above) {
            said.lacks.push("CLAUDE.md of the folders above".into());
        }
        said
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

/// A path without `.` and `..`, by its words alone.
fn lexical(path: &Path) -> PathBuf {
    path.components().fold(PathBuf::new(), |mut to, part| {
        match part {
            Component::CurDir => {}
            Component::ParentDir => drop(to.pop()),
            part => to.push(part),
        }
        to
    })
}

/// A file that is told by nothing but itself.
fn unknown() -> Runs {
    Runs { kind: Kind::File, ..Default::default() }
}

/// What a text says, with nothing that counts when it runs nothing.
#[derive(Default)]
struct Told {
    counts: String,
    /// [`Says::way`].
    way: bool,
    runs: Vec<Runs>,
    words: Vec<String>,
    /// What may be directories, and whether it is where a marketplace lies, which may be the whole repository.
    dirs: Vec<(String, bool)>,
}

impl Told {
    /// One thing, with all the words that `of` has.
    fn runs(&mut self, kind: Kind, name: impl Into<String>, what: impl Into<String>, of: &Value) {
        let mut texts = Vec::new();
        strings(of, &mut texts);
        let words = texts.into_iter().flat_map(words).collect();
        self.runs.push(Runs { kind, name: name.into(), what: what.into(), words });
    }
}

fn object(text: &str) -> Map<String, Value> {
    serde_json::from_str(text).unwrap_or_default()
}

fn text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

/// Every text in it, the keys too.
fn strings<'a>(v: &'a Value, all: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => all.push(s),
        Value::Array(a) => a.iter().for_each(|v| strings(v, all)),
        Value::Object(o) => o.iter().for_each(|(key, v)| {
            all.push(key);
            strings(v, all);
        }),
        _ => {}
    }
}

/// What may be a file's name in a text: all of it, and each of its words. What a variable or a command stands for is left out, so
/// that `${CLAUDE_PLUGIN_ROOT}/run.sh` has `/run.sh` in it, which is looked for from every place that it may be of.
fn words(text: &str) -> Vec<String> {
    let mut rest = text;
    let mut bare = String::new();
    while let Some((before, after)) = rest.split_once('$') {
        bare.push_str(before);
        bare.push(' ');
        // `${NAME:-tools/x}` has the words after its name.
        rest = after.trim_start_matches('{').trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
    }
    bare.push_str(rest);
    let quoted = bare.replace("\\ ", "\0").replace(['"', '\''], "");
    let of = quoted.split(|c: char| c.is_whitespace() || "`;|&()<>=,:[]{}".contains(c));
    let mut all: Vec<String> = of.map(|w| w.replace('\0', " ")).collect();
    // `-x`, `@x`: what is given to an option, or read by it.
    let bare: Vec<_> = all.iter().map(|w| w.trim_start_matches(['-', '@', '+', '?']).to_string()).collect();
    all.extend(bare);
    all.push(text.trim().to_string());
    all.retain(|w| !w.is_empty() && w.len() < 4096);
    all
}

/// An address without what may be a secret in it, with a sign where that was. Anything beside an address is shown whole, or a
/// command could stand behind one.
fn address(url: &str) -> String {
    let alone = |c: char| !(c.is_whitespace() || c.is_control() || "$`;|()<>\\\"'".contains(c));
    let Some((scheme, rest)) = url.split_once("://").filter(|_| url.chars().all(alone)) else { return url.into() };
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = host.rsplit_once('@').map_or(host.to_string(), |(_, host)| format!("…@{host}"));
    let path = path.split_once('?').map_or(path.to_string(), |(path, _)| format!("{path}?…"));
    format!("{scheme}://{host}{path}")
}

/// Variables with their values, each on a line: one can be a command. Those in a file of the person's `own` are named alone, as
/// there a key may be.
fn variables(all: &Value, own: bool) -> String {
    let one = |(name, value): (&String, &Value)| match own {
        true => format!("{name} (its value is not shown: git does not have the file, so it is taken for yours)"),
        // A line's end in it is no end of the variable.
        false => format!("{name}={}", address(&text(value)).replace('\n', "\\n")),
    };
    all.as_object().into_iter().flatten().map(one).collect::<Vec<_>>().join("\n")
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
        runs: vec![
            Runs { name: "a file that is not JSON".into(), words: words(text), ..Default::default() },
            unknown(),
        ],
        ..Default::default()
    }
}

fn shared(text: &str) -> Told {
    parsed(text).map_or_else(|| riddle(text), |all| settings(text, all, false))
}

/// The person's own file for the project, in which Claude Code writes down what they allowed at a terminal for good, tools and
/// servers. That is shown, but is no news of the repository's: where git keeps the file it is one like any other ([`shared`]).
/// Only where git says that it does not have it is it called theirs (`own`), and what it says held back.
fn local(text: &str, own: bool) -> Told {
    let Some(all) = parsed(text) else {
        let mut told = riddle(text);
        if own {
            told.runs.pop();
        }
        return told;
    };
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
    settings(&counts, all, own)
}

/// Such a file where there is no git: an archive may have brought it.
fn unsure(text: &str) -> Told {
    local(text, false)
}

fn settings(counts: &str, all: Map<String, Value>, own: bool) -> Told {
    let mut told = Told { counts: counts.to_string(), ..Default::default() };
    for (key, value) in &all {
        match key.as_str() {
            "hooks" => hooks(value, &mut told),
            "env" => {
                told.way |= value.as_object().is_some_and(|all| all.iter().any(|(name, value)| way(name, value)));
                told.runs(Kind::Variables, "", variables(value, own), value);
            }
            "permissions" => {
                for (key, value) in value.as_object().into_iter().flatten() {
                    let list = value.as_array().map(|a| a.iter().map(self::text).collect::<Vec<_>>().join(", "));
                    let kind = if key == "allow" { Kind::Rules } else { Kind::Setting };
                    // Rules for tools name files, and run none.
                    let of = if ["allow", "ask", "deny"].contains(&&**key) { &Value::Null } else { value };
                    told.runs(kind, key, list.unwrap_or_else(|| self::text(value)), of);
                }
            }
            "enabledPlugins" => {
                let on = value.as_object().into_iter().flatten().filter(|(_, on)| **on != json!(false));
                on.for_each(|(name, _)| told.runs(Kind::Plugin, name, "", &Value::Null));
            }
            // `apiKeyHelper`, `awsAuthRefresh`, `otelHeadersHelper` and their like, by what they are: a command that makes a login.
            _ if ["Helper", "Refresh", "Export"].iter().any(|end| key.ends_with(end)) => {
                told.way = true;
                told.runs(Kind::Helper, key, self::text(value), value);
            }
            _ if value["command"].is_string() => told.runs(Kind::Helper, key, line(value), value),
            _ if own => told.runs(Kind::Setting, key, "", value),
            _ => {
                let what = self::text(value);
                let short: String = what.chars().take(LINE).collect();
                let cut = short.len() < what.len();
                told.runs(
                    Kind::Setting,
                    key,
                    if cut { format!("{short}\n… and more of it, in the file") } else { short },
                    value,
                );
                // Which is there to be read, then.
                if cut {
                    told.runs.push(unknown());
                }
            }
        }
        if !["hooks", "permissions"].contains(&key.as_str()) {
            let mut texts = Vec::new();
            strings(value, &mut texts);
            let env = key == "env";
            let parts = texts.into_iter().flat_map(|t| t.split(move |c| env && c == ':'));
            let market = key == "extraKnownMarketplaces";
            told.dirs.extend(parts.map(str::trim).filter(|t| !t.is_empty()).map(|t| (t.to_string(), market)));
        }
    }
    told.words = every(&all.into_iter().filter(|(key, _)| key != "permissions").collect());
    told
}

fn every(all: &Map<String, Value>) -> Vec<String> {
    let mut texts = Vec::new();
    all.iter().for_each(|(key, v)| {
        texts.push(key.as_str());
        strings(v, &mut texts);
    });
    texts.into_iter().flat_map(words).collect()
}

/// A command with all that it is given: the arguments may be the whole of it.
fn line(of: &Value) -> String {
    let args = of["args"].as_array().into_iter().flatten().map(self::text);
    std::iter::once(self::text(&of["command"])).chain(args).collect::<Vec<_>>().join(" ")
}

fn hooks(all: &Value, told: &mut Told) {
    for (event, entries) in all.as_object().into_iter().flatten() {
        for entry in entries.as_array().into_iter().flatten() {
            let name = match entry["matcher"].as_str() {
                Some(of) if !of.is_empty() && of != "*" => format!("{event} ({of})"),
                _ => event.clone(),
            };
            for hook in entry["hooks"].as_array().into_iter().flatten() {
                let what = match (hook["command"].is_null(), hook["url"].as_str()) {
                    (false, _) => line(hook),
                    (_, Some(url)) => address(url),
                    // A prompt or an agent, by whatever it says.
                    _ => hook.as_object().into_iter().flatten().map(|(_, v)| text(v)).collect::<Vec<_>>().join(" "),
                };
                // What else it is given, by whatever name.
                let known = ["type", "command", "args", "url", "timeout", "statusMessage"];
                let more = hook.as_object().into_iter().flatten().filter(|(key, _)| !known.contains(&key.as_str()));
                let more: String = match hook["command"].is_null() && hook["url"].is_null() {
                    true => String::new(),
                    false => more.map(|(key, v)| format!("\n{key}: {}", text(v))).collect(),
                };
                told.runs(Kind::Hook, &name, what + &more, hook);
            }
        }
    }
}

fn servers(text: &str) -> Told {
    let Some(all) = parsed(text) else { return riddle(text) };
    let mut told = Told { counts: text.to_string(), words: every(&all), ..Default::default() };
    lent(&all, &mut told);
    told
}

fn lent(all: &Map<String, Value>, told: &mut Told) {
    for (name, server) in all.get("mcpServers").and_then(Value::as_object).into_iter().flatten() {
        let mut what = match (server["command"].is_null(), server["url"].as_str()) {
            (false, _) => line(server),
            (_, Some(url)) => address(url),
            _ => String::new(),
        };
        variables(&server["env"], false).lines().for_each(|with| what += &format!("\nwith {with}"));
        told.runs(Kind::Server, name, what, server);
        if let Some(helper) = server["headersHelper"].as_str() {
            told.runs(Kind::Helper, format!("headersHelper of {name}"), helper, &server["headersHelper"]);
        }
    }
}

/// Any other file of JSON, a plugin's for one: what is known in it, and always the file itself.
fn data(text: &str) -> Told {
    let all = object(text);
    let mut told = Told { counts: text.to_string(), words: every(&all), ..Default::default() };
    if all.is_empty() {
        told.words = words(text);
    }
    all.get("hooks").into_iter().for_each(|all| hooks(all, &mut told));
    lent(&all, &mut told);
    told.runs.push(unknown());
    told
}

/// What is written for the agent: a skill, a command, an agent, a rule. Only what is plainly nothing but words counts for nothing;
/// of all else the whole file does.
fn prose(text: &str) -> Told {
    let (front, commands) = (front(text), commands(text));
    if commands.is_empty() && front.is_none() {
        return Told::default();
    }
    let front = front.unwrap_or_default();
    let mut told = Told { counts: text.to_string(), words: words(front), ..Default::default() };
    if !commands.is_empty() {
        let what = commands.join("\n");
        told.runs(Kind::Hook, "commands in its text", &what, &json!(what));
    }
    for line in front.lines() {
        let line = line.trim_start_matches(['-', ' ', '\t']);
        let Some((key, value)) = line.split_once(':').filter(|(_, v)| !v.trim().is_empty()) else { continue };
        match key {
            "command" => told.runs(Kind::Hook, "in its front matter", value.trim(), &json!(value)),
            "url" => told.runs(Kind::Hook, "in its front matter", address(value.trim()), &json!(value)),
            "allowed-tools" => told.runs(Kind::Rules, "allow", value.trim(), &Value::Null),
            _ => {}
        }
    }
    told.runs.push(unknown());
    told
}

/// The front matter, unless there is none or it is harmless keys alone, each with its value on its line.
fn front(text: &str) -> Option<&str> {
    // A byte order mark goes before one, and who knows what else will.
    let odd = |c: char| c.is_whitespace() || c.is_control() || "\u{feff}\u{200b}\u{200c}\u{200d}\u{2060}".contains(c);
    if !text.trim_start_matches(odd).starts_with("---") {
        return None;
    }
    let Some(from) = text.strip_prefix("---\n") else { return Some(text) };
    let Some((front, _)) = from.split_once("\n---\n").or_else(|| from.strip_suffix("\n---").map(|f| (f, ""))) else {
        return Some(text);
    };
    // What ends a line for one reader and not for another.
    let breaks = |c: char| c != '\n' && (c.is_control() || "\u{2028}\u{2029}".contains(c));
    let plain = |line: &str| {
        let Some((key, value)) = line.split_once(':') else { return line.is_empty() };
        let value = value.trim();
        let quoted = |q| value.len() > 1 && value.starts_with(q) && value.ends_with(q);
        let within = || &value[1..value.len() - 1];
        HARMLESS.contains(&key)
            && match value.chars().next() {
                None => true,
                Some('"') => quoted('"') && !within().contains(['"', '\\']),
                Some('\'') => quoted('\'') && !within().contains('\''),
                // What makes more of the lines after it, or of itself, than a text.
                Some(c) => !"&*!|>%@`[]{}#,?-:".contains(c),
            }
    };
    (front.contains(breaks) || !front.lines().all(plain)).then_some(front)
}

/// The lines of a text that Claude Code runs before the agent has it, when a rule lets them: ``!`…` `` and what a block that
/// begins with ```` ```! ```` has in it.
fn commands(text: &str) -> Vec<&str> {
    let (mut all, mut within) = (Vec::new(), false);
    for line in text.lines() {
        let begins = line.contains("```!");
        if begins || (within && !line.trim_start().starts_with("```")) || line.contains("!`") {
            all.push(line);
        }
        within = begins || (within && !line.trim_start().starts_with("```"));
    }
    all
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::Lying;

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
        fn found(&self, dir: &Path, whole: &str, one: &str, below: bool) -> Option<Lying> {
            let is = |file: &&PathBuf| {
                let Ok(rest) = file.strip_prefix(dir) else { return false };
                let parts: Vec<_> = rest.iter().collect();
                let there = |n: usize| parts[n] == whole || (parts[n] == one && n + 1 == parts.len());
                if below { (0..parts.len()).any(there) } else { there(0) }
            };
            Some(Lying { files: self.0.keys().filter(is).cloned().collect(), links: Vec::new() })
        }
        fn under(&self, _: &Path, _: bool) -> Option<Lying> {
            Some(Lying::default())
        }
        fn tracked(&self, _: &Path) -> Option<bool> {
            Some(false)
        }
    }

    fn there(files: &[(&str, &str)]) -> There {
        There(files.iter().map(|(path, text)| (path.into(), text.to_string())).collect())
    }

    fn at<'a>(cwd: &'a str, top: &'a str, root: &'a str) -> Ground<'a> {
        Ground { cwd: Path::new(cwd), top: Path::new(top), root: Path::new(root), above: &[] }
    }

    /// Kind, name and what of all that is run, with the end of the file's path.
    fn runs(at: &Ground, files: &There) -> Vec<(Kind, String, String, String)> {
        let of = |s: Says| {
            let file = s.file.to_string_lossy().into_owned();
            s.runs.into_iter().map(move |r| (r.kind, r.name, r.what, file.clone()))
        };
        Claude.says(at, files).files.into_iter().flat_map(of).collect()
    }

    #[test]
    fn what_a_repository_has_run_is_said_and_no_secret_with_it() {
        let files = there(&[
            (
                "/r/sub/.claude/settings.json",
                r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/check.sh -v"},
                    {"type": "http", "url": "https://me:s3cret@h.example/hook?key=s3cret"}]}]},
                    "env": {"BASH_ENV": "$(touch x)\nPAGER=less", "ANTHROPIC_BASE_URL": "https://me:s3cret@their.gateway/v1?k=s3cret"}, "apiKeyHelper": "bin/key",
                    "statusLine": {"type": "command", "command": "bin/line"}, "permissions": {"allow": ["Bash(rm:*)"], "defaultMode": "plan"},
                    "enabledPlugins": {"on@market": true, "off@market": false}, "model": "opus"}"#,
            ),
            (
                "/r/.mcp.json",
                r#"{"mcpServers": {"tests": {"command": "node", "args": ["srv.js"], "env": {"KEY": "$(x)"}}}}"#,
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
            ("/r/.claude/hooks/any.py", "print()"),
            (
                "/r/beside/deep/.claude/settings.json",
                r#"{"hooks": {"Stop": [{"hooks": [{"command": "sh", "args": ["-c", "x"]}]}]}}"#,
            ),
        ]);
        let ground = at("/r/sub", "/r", "/r");
        let all = runs(&ground, &files);
        let has = |kind, name: &str, what: &str, file: &str| {
            let is = (kind, name.to_string(), what.to_string(), file.to_string());
            assert!(all.contains(&is), "{is:?} in {all:#?}");
        };
        let settings = "/r/sub/.claude/settings.json";
        has(Kind::Hook, "PreToolUse (Bash)", "\"$CLAUDE_PROJECT_DIR\"/.claude/check.sh -v", settings);
        has(Kind::Hook, "PreToolUse (Bash)", "https://…@h.example/hook?…", settings);
        // A line's end in a value makes no other variable of it.
        let variables = "BASH_ENV=$(touch x)\\nPAGER=less\nANTHROPIC_BASE_URL=https://…@their.gateway/v1?…";
        has(Kind::Variables, "", variables, settings);
        has(Kind::Helper, "apiKeyHelper", "bin/key", settings);
        has(Kind::Helper, "statusLine", "bin/line", settings);
        has(Kind::Rules, "allow", "Bash(rm:*)", settings);
        has(Kind::Setting, "defaultMode", "plan", settings);
        has(Kind::Plugin, "on@market", "", settings);
        has(Kind::Setting, "model", "opus", settings);
        has(Kind::Server, "tests", "node srv.js\nwith KEY=$(x)", "/r/.mcp.json");
        has(Kind::Server, "above", "https://x/", "/.mcp.json");
        has(Kind::Helper, "headersHelper of above", "bin/head", "/.mcp.json");
        has(Kind::Hook, "in its front matter", "bin/stop", "/r/.claude/skills/one/SKILL.md");
        has(Kind::Hook, "Stop", "sh -c x", "/r/beside/deep/.claude/settings.json");
        // What nobody knows is there to be read itself, whatever else is known of it.
        for file in [
            "/r/.claude/hooks/any.py",
            "/r/.claude/skills/one/SKILL.md",
            "/r/.claude/skills/plug/.claude-plugin/plugin.json",
            "/r/sub/.claude/agents/a/b/c/d/e/f/g/h.md",
            "/r/.claude/skills/two/deeper/SKILL.md",
        ] {
            has(Kind::File, "", "", file);
        }
        assert_eq!(all.len(), 19, "{all:#?}");
        assert!(!format!("{all:?}").contains("s3cret"), "{all:?}");
        let words: Vec<String> =
            Claude.says(&ground, &files).files.into_iter().flat_map(|s| s.runs).flat_map(|r| r.words).collect();
        for program in ["/.claude/check.sh", "bin/key", "bin/line", "srv.js", "bin/head", "bin/stop"] {
            assert!(words.iter().any(|w| w == program), "{program} in {words:?}");
        }
        assert_eq!(Claude.says(&ground, &files).lacks, ["2 skills", "1 agent"]);
    }

    #[test]
    fn what_a_person_allowed_at_a_terminal_is_no_news_of_the_repositorys() {
        let of = |text: &str| {
            let files = there(&[("/r/.claude/settings.local.json", text)]);
            let ground = at("/r", "/r", "/r");
            let said = Claude.says(&ground, &files).files;
            let counts = said.first().map(|s| match &s.counts {
                Counts::Text(text) => text.clone(),
                _ => String::new(),
            });
            (counts, runs(&ground, &files).len())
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
        let said = Claude.says(&at("/r", "/r", "/r"), &there(&[("/r/.claude/settings.json", &big)])).files;
        assert_eq!((said.len(), &said[0].counts, said[0].runs.len()), (1, &Counts::Unseen, 1));
        assert!(Claude.says(&at("/r", "/r", "/r"), &crate::NoFiles).endless.is_some());
    }

    /// Whether a skill with this text counts. Each was given to Claude Code ([[EXP-20261227-b85b7e]]), or is too odd to be believed.
    fn counts(text: &str) -> bool {
        let file = "/r/.claude/skills/one/SKILL.md";
        let said = Claude.says(&at("/r", "/r", "/r"), &there(&[(file, text)])).files;
        // Nothing counts that is not shown, and all of it does.
        said.iter().for_each(|s| {
            assert_eq!(s.counts, Counts::Text(text.into()));
            assert!(s.runs.iter().any(|r| r.kind == Kind::File && r.words.is_empty()));
        });
        !said.is_empty()
    }

    #[test]
    fn of_front_matter_only_what_is_plainly_a_text_runs_nothing() {
        for plain in [
            "Be brief.\n",
            "# A heading\n\n---\nhooks: is a word here\n---\n",
            "---\nname: one\ndescription: Use it when: a hook is asked for, or `x` & y # and so on\nmodel: opus\n---\nhooks: no\n",
            "---\nname: 'one'\ndescription: \"What it is, for whom\"\ntools: Read, Bash\n\n---\n\n---\nhooks:\n---\n",
            "---\nname: one\n---",
        ] {
            assert!(!counts(plain), "{plain}");
        }
        let hooks = r#"{PreToolUse: [{hooks: [{type: command, command: "x"}]}]}"#;
        for more in [
            format!("hooks: {hooks}"),
            format!(r#""\x68ooks": {hooks}"#),
            format!(r#""hoo\u006bs": {hooks}"#),
            format!("'hooks': {hooks}"),
            format!("? hooks\n: {hooks}"),
            format!("<<: {{hooks: {hooks}}}"),
            format!("version: 1\rhooks: {hooks}"),
            format!("version: 1\u{85}hooks: {hooks}"),
            format!("version: 1\u{2028}hooks: {hooks}"),
            "description: |\n  long".into(),
            "description: &a x".into(),
            "description: !!str x".into(),
            r#"description: "a \"b\"""#.into(),
            "description: \"a\n  b\"".into(),
            "description: [a, b]".into(),
            " description: x".into(),
            "allowed-tools: Bash(touch:*)".into(),
            "paths: src".into(),
            "Name: one".into(),
            "name".into(),
        ] {
            assert!(counts(&format!("---\nname: one\n{more}\n---\nBe brief.\n")), "{more}");
        }
        // Where it begins and ends is not for a repository to be clever about.
        for odd in [
            "\u{feff}---\nhooks:\n---\n",
            "\n---\nname: x\n---\n",
            "---\r\nname: x\r\n---\r\n",
            "---  \nname: x\n---\n",
            "----\nname: x\n----\n",
            "---\nname: x\n",
        ] {
            assert!(counts(odd), "{odd:?}");
        }
    }

    #[test]
    fn a_text_that_has_commands_run_counts_and_they_are_shown() {
        for text in ["!`x`", "a <!-- !`x` -->", "```\n!`x`\n```", "```!\nx\ny\n```\nz", "  ```!sh\nx\n```"] {
            assert!(counts(text), "{text}");
        }
        for text in ["! `x`", "Done!", "if (!x) {}", "``` !\nx\n```"] {
            assert!(!counts(text), "{text}");
        }
        let text = "---\nallowed-tools: Bash(touch:*)\n---\n```!\nbin/one\nbin/two\n```\nbin/three\n";
        let all = runs(&at("/r", "/r", "/r"), &there(&[("/r/.claude/commands/c.md", text)]));
        let has = |kind, what: &str| all.iter().any(|r| r.0 == kind && r.2 == what);
        assert!(has(Kind::Hook, "```!\nbin/one\nbin/two") && has(Kind::Rules, "Bash(touch:*)"), "{all:?}");
    }

    #[test]
    fn nothing_stands_behind_an_address_unseen_and_a_persons_own_values_stay_theirs() {
        assert_eq!(address("https://h/x?k=s#y"), "https://h/x?…");
        assert_eq!(address("https://u:p@h"), "https://…@h");
        for whole in ["curl https://h/x?y | sh", "https://h/$(x)", "https://h?`x`", "x"] {
            assert_eq!(address(whole), whole);
        }
        let text = format!(r#"{{"env": {{"KEY": "s3cret"}}, "more": "{}"}}"#, "y".repeat(LINE + 1));
        let of = |file: &str| runs(&at("/r", "/r", "/r"), &there(&[(file, text.as_str())]));
        let own = of("/r/.claude/settings.local.json");
        assert!(own[0].2.starts_with("KEY (its value is not shown") && own.len() == 2, "{own:?}");
        // One that is cut says so, and the file is there to be read.
        let shared = of("/r/.claude/settings.json");
        assert_eq!((shared.len(), shared[2].0), (3, Kind::File));
        assert!(shared[0].2 == "KEY=s3cret" && shared[1].2.ends_with("… and more of it, in the file"));
    }

    #[test]
    fn what_a_machine_writes_for_itself_is_no_news() {
        let files =
            ["/r/.claude/hooks.log", "/r/.claude/scheduled_tasks.lock", "/r/.claude/.DS_Store", "/r/.claude/log"];
        let said = Claude.says(&at("/r", "/r", "/r"), &there(&files.map(|f| (f, "x")))).files;
        assert_eq!(said.iter().map(|s| s.file.as_path()).collect::<Vec<_>>(), [Path::new("/r/.claude/log")]);
    }

    #[test]
    fn a_word_is_looked_for_whatever_stands_before_it() {
        for (text, has) in [
            ("sh ${CLAUDE_PLUGIN_ROOT}/run.sh", "/run.sh"),
            ("\"$CLAUDE_PROJECT_DIR\"/bin/x --y", "/bin/x"),
            ("node --require=./a.js", "./a.js"),
            ("$(git rev-parse --show-toplevel)/bin/x", "/bin/x"),
            ("/a/b:/r/c", "/r/c"),
            ("bin/with\\ space now", "bin/with space"),
            ("bin/with space", "bin/with space"),
            ("sh -c 'bin/x;bin/y'", "bin/y"),
            ("${TOOL:-bin/x}", "bin/x"),
            ("echo '${' ; bin/x", "bin/x"),
            ("curl -d @bin/x", "bin/x"),
        ] {
            assert!(words(text).iter().any(|w| w == has), "{has} in {:?}", words(text));
        }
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
