//! The defaults Claude Code saves when `/model` or `/effort` is typed at its terminal
//! (EXP-20261222-e14df0, RUN-20261222-e5n60a): "saved as your default for new sessions", the
//! `model` and `effortLevel` of its `settings.json`. A switch the node types for one session
//! reads them before and puts them back after (ADR-0093), or what the person has set since. The
//! file is edited in place, value by value, so the person's own layout and key order stay as they
//! were.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

/// The defaults one switch types over.
pub struct Switch {
    settings: PathBuf,
    /// Empty when the file cannot be read as a JSON object: then nothing is put back.
    keys: Vec<Key>,
}

struct Key {
    name: &'static str,
    /// The person's own: what was there before, or the last other than the switch's seen since.
    theirs: Option<Value>,
    typed: String,
    /// Whether what was typed has been seen there.
    saved: bool,
}

impl Key {
    /// What was typed without a window's size, `opus` of `opus[1m]`.
    fn alias(&self) -> &str {
        self.typed.split('[').next().unwrap_or_default()
    }

    /// Whether `value` is what Claude Code saves for what was typed: that, or the model an alias
    /// stands for, which has the alias in its name; for `default` none at all.
    fn is_typed(&self, value: Option<&Value>) -> bool {
        match value.map(|v| v.as_str().unwrap_or_default()) {
            None => self.typed == "default",
            Some(v) => v == self.typed || self.name == "model" && v.starts_with("claude-") && v.contains(self.alias()),
        }
    }
}

impl Switch {
    /// Reads the defaults in `settings` before `model` and `effort` are typed, each empty when it
    /// is not.
    pub fn begin(settings: PathBuf, model: &str, effort: &str) -> Self {
        let text = std::fs::read_to_string(&settings).unwrap_or_else(|_| "{}".into());
        let now = object(&text);
        let typed = [("model", model), ("effortLevel", effort)].into_iter().filter(|(_, v)| !v.is_empty());
        let key = |(name, typed): (&'static str, &str)| {
            Some(Key { name, theirs: now.as_ref()?.get(name).cloned(), typed: typed.into(), saved: false })
        };
        Self { keys: typed.filter_map(key).collect(), settings }
    }

    /// Notes what has been saved since.
    fn look(&mut self) {
        let Some(now) = std::fs::read_to_string(&self.settings).ok().as_deref().and_then(object) else { return };
        for k in &mut self.keys {
            let now = now.get(k.name);
            if k.is_typed(now) {
                // The person's own may be the same model by another name.
                k.saved |= now != k.theirs.as_ref() || now.is_some_and(|v| *v == k.typed.as_str());
            } else {
                k.theirs = now.cloned();
            }
        }
    }

    /// Waits for `pause`, looking meanwhile.
    pub async fn pause(&mut self, pause: Duration) {
        let until = tokio::time::Instant::now() + pause;
        while tokio::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
            self.look();
        }
    }

    /// Waits at most `limit` for the model typed to be there.
    pub async fn saved(&mut self, limit: Duration) {
        let until = tokio::time::Instant::now() + limit;
        let waits = |k: &Key| k.name == "model" && !k.saved;
        while self.keys.iter().any(waits) && tokio::time::Instant::now() < until {
            self.pause(Duration::from_millis(50)).await;
        }
    }

    /// Puts the person's own back where the switch's value stands. Everything else stays as it is.
    pub fn put_back(mut self) -> std::io::Result<()> {
        self.look();
        let Ok(mut text) = std::fs::read_to_string(&self.settings) else { return Ok(()) };
        let original = text.clone();
        for k in &self.keys {
            let Some(now) = object(&text).map(|o| o.get(k.name).cloned()) else { return Ok(()) };
            if now == k.theirs || !k.is_typed(now.as_ref()) {
                continue;
            }
            match put(&text, k.name, k.theirs.as_ref()) {
                Some(t) => text = t,
                None => return Ok(()),
            }
        }
        if text != original {
            std::fs::write(&self.settings, text)?;
        }
        Ok(())
    }
}

fn object(text: &str) -> Option<serde_json::Map<String, Value>> {
    serde_json::from_str(text).ok()
}

/// `text`, a JSON object, with its top-level `key` set to `value`, or removed for `None`;
/// `None` when the result would not be the object meant.
pub fn put(text: &str, key: &str, value: Option<&Value>) -> Option<String> {
    let mut obj: Value = serde_json::from_str(text).ok()?;
    let out = match (span(text, key), value) {
        (Some((_, at, end)), Some(v)) => format!("{}{}{}", &text[..at], v, &text[end..]),
        (Some((start, _, end)), None) => {
            let rest = &text[end..];
            let after = rest.trim_start();
            if let Some(after) = after.strip_prefix(',') {
                // An entry follows: drop this one and its comma, up to the next key.
                let next = text.len() - after.trim_start().len();
                format!("{}{}", &text[..start], &text[next..])
            } else {
                // The last entry: drop the comma before it too, when there is one.
                let before = text[..start].trim_end();
                let cut = before.strip_suffix(',').map_or(start, str::len);
                format!("{}{}", &text[..cut], rest)
            }
        }
        (None, Some(v)) => {
            let close = text.rfind('}')?;
            let body = text[..close].trim_end();
            let sep = if body.ends_with('{') { "" } else { "," };
            format!("{body}{sep}\n  {}: {v}\n{}", Value::from(key), &text[close..])
        }
        (None, None) => return Some(text.to_string()),
    };
    let o = obj.as_object_mut()?;
    match value {
        Some(v) => o.insert(key.to_string(), v.clone()),
        None => o.remove(key),
    };
    (serde_json::from_str::<Value>(&out).ok()? == obj).then_some(out)
}

/// Where the top-level `key`'s entry is in `text`: the key's start, its value's start and
/// the value's end.
fn span(text: &str, key: &str) -> Option<(usize, usize, usize)> {
    let b = text.as_bytes();
    let (mut depth, mut i) = (0usize, 0usize);
    while i < b.len() {
        match b[i] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            b'"' => {
                let end = string_end(b, i)?;
                let after = text[end..].trim_start();
                if depth == 1 && after.starts_with(':') && serde_json::from_str::<String>(&text[i..end]).ok()? == key {
                    let at = text.len() - after[1..].trim_start().len();
                    return Some((i, at, value_end(b, at)?));
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The index just past the string that starts at `i`.
fn string_end(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return Some(j + 1),
            _ => j += 1,
        }
    }
    None
}

/// The index just past the value that starts at `i`.
fn value_end(b: &[u8], i: usize) -> Option<usize> {
    match *b.get(i)? {
        b'"' => string_end(b, i),
        b'{' | b'[' => {
            let (mut depth, mut j) = (0usize, i);
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = string_end(b, j)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            None
        }
        _ => Some(
            i + b[i..]
                .iter()
                .position(|c| matches!(c, b',' | b'}' | b']' | b'\n' | b' ' | b'\r' | b'\t'))
                .unwrap_or(b.len() - i),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SETTINGS: &str =
        "{\n  \"permissions\": {\"model\": \"nested\"},\n  \"model\": \"claude-opus-5-6\",\n  \"theme\": \"dark\"\n}\n";

    #[test]
    fn a_value_is_put_back_in_place() {
        let t = put(SETTINGS, "model", Some(&json!("opus"))).unwrap();
        assert_eq!(t, SETTINGS.replace("\"claude-opus-5-6\"", "\"opus\""), "only the top-level value changes");
    }

    #[test]
    fn a_key_claude_code_added_is_removed() {
        let t = put(SETTINGS, "model", None).unwrap();
        assert_eq!(t, "{\n  \"permissions\": {\"model\": \"nested\"},\n  \"theme\": \"dark\"\n}\n");
        let last = put(SETTINGS, "theme", None).unwrap();
        assert_eq!(last, "{\n  \"permissions\": {\"model\": \"nested\"},\n  \"model\": \"claude-opus-5-6\"\n}\n");
    }

    #[test]
    fn a_key_claude_code_removed_comes_back() {
        let t = put(SETTINGS, "effortLevel", Some(&json!("high"))).unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        assert_eq!((v["effortLevel"].as_str(), v["theme"].as_str()), (Some("high"), Some("dark")));
        assert_eq!(put("{}", "model", Some(&json!("opus"))).unwrap(), "{\n  \"model\": \"opus\"\n}");
    }

    /// The file after a switch to `model` and `low` from `before`, with `saved` written meanwhile.
    fn switched(before: Option<&str>, model: &str, saved: &[&str]) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        if let Some(before) = before {
            std::fs::write(&path, before).unwrap();
        }
        let mut switch = Switch::begin(path.clone(), model, "low");
        for text in saved {
            std::fs::write(&path, text).unwrap();
            switch.look();
        }
        switch.put_back().unwrap();
        std::fs::read_to_string(&path).unwrap()
    }

    #[test]
    fn a_switch_leaves_the_defaults_as_they_were() {
        // What Claude Code does on `/model claude-sonnet-5-6` and `/effort low`.
        let before = "{\n  \"model\": \"opus\",\n  \"env\": {}\n}\n";
        let saved = "{\n  \"model\": \"claude-sonnet-5-6\",\n  \"env\": {},\n  \"effortLevel\": \"low\"\n}\n";
        assert_eq!(switched(Some(before), "claude-sonnet-5-6", &[saved]), before);
        // An alias it saves as something else.
        assert_eq!(switched(Some(before), "sonnet", &[saved]), before);
        assert_eq!(switched(Some(before), "sonnet[1m]", &[&saved.replace("5-6", "5-6[1m]")]), before);
        assert_eq!(switched(Some(before), "default", &["{\n  \"env\": {}\n}\n"]).matches("opus").count(), 1);
        // No file before: nothing to put back but what Claude Code added.
        assert_eq!(switched(None, "haiku", &[r#"{"model": "haiku"}"#]), "{}");
    }

    #[test]
    fn a_default_the_person_sets_meanwhile_is_theirs() {
        let before = r#"{"model": "opus"}"#;
        let (ours, theirs) = (r#"{"model": "haiku"}"#, r#"{"model": "sonnet"}"#);
        assert_eq!(switched(Some(before), "haiku", &[ours, theirs]), theirs);
        // Set before Claude Code saves the switch's, or when it saves none, it is theirs too.
        assert_eq!(switched(Some(before), "haiku", &[theirs]), theirs);
        assert_eq!(switched(Some(before), "haiku", &[theirs, ours]), theirs);
        assert_eq!(switched(Some(before), "haiku", &[theirs, r#"{"model": "claude-haiku-4-5"}"#]), theirs);
        // An effort is not saved there by 2.1.354 (RUN-20261222-ebmn40): another than the one typed is
        // the person's.
        let effort = r#"{"model": "opus", "effortLevel": "high"}"#;
        assert_eq!(switched(Some(before), "haiku", &[effort]), effort);
        // A key that was not typed is no business of the switch.
        assert_eq!(switched(Some(before), "", &[theirs]), theirs);
    }
}
