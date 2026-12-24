//! The defaults Claude Code saves when `/model` or `/effort` is typed at its terminal
//! (EXP-20261222-e14df0, RUN-20261222-e5n60a): "saved as your default for new sessions", the
//! `model` and `effortLevel` of its `settings.json`. A switch the node types for one session
//! reads them before and puts them back after (ADR-0093). The file is edited in place, value
//! by value, so the person's own layout and key order stay as they were.

use std::path::Path;

use serde_json::Value;

/// The keys a typed `/model` and `/effort` save.
pub const KEYS: [&str; 2] = ["model", "effortLevel"];

/// The saved defaults, each key's value or `None` when unset; `None` overall when the file
/// cannot be read as a JSON object (then nothing is put back).
pub type Kept = Option<Vec<(&'static str, Option<Value>)>>;

/// Reads the defaults in `settings` before a switch.
pub fn read(settings: &Path) -> Kept {
    let text = std::fs::read_to_string(settings).unwrap_or_else(|_| "{}".into());
    let v: Value = serde_json::from_str(&text).ok()?;
    let o = v.as_object()?;
    Some(KEYS.iter().map(|k| (*k, o.get(*k).cloned())).collect())
}

/// Puts back what [`read`] found, for the keys that changed; leaves everything else as it is.
pub fn restore(settings: &Path, kept: &Kept) -> std::io::Result<()> {
    let Some(kept) = kept else { return Ok(()) };
    let Ok(mut text) = std::fs::read_to_string(settings) else { return Ok(()) };
    let original = text.clone();
    for (key, value) in kept {
        let now: Option<Value> = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get(*key).cloned());
        if now == *value {
            continue;
        }
        match put(&text, key, value.as_ref()) {
            Some(t) => text = t,
            None => return Ok(()),
        }
    }
    if text != original {
        std::fs::write(settings, text)?;
    }
    Ok(())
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

    #[test]
    fn a_switch_leaves_the_defaults_as_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{\n  \"model\": \"opus\",\n  \"env\": {}\n}\n").unwrap();
        let kept = read(&path);
        // What Claude Code does on `/model claude-sonnet-5-6` and `/effort low`.
        std::fs::write(
            &path,
            "{\n  \"model\": \"claude-sonnet-5-6\",\n  \"env\": {},\n  \"effortLevel\": \"low\"\n}\n",
        )
        .unwrap();
        restore(&path, &kept).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n  \"model\": \"opus\",\n  \"env\": {}\n}\n");
        // No file before: nothing to put back but what Claude Code added.
        let gone = dir.path().join("none.json");
        let kept = read(&gone);
        std::fs::write(&gone, "{\"model\": \"haiku\"}").unwrap();
        restore(&gone, &kept).unwrap();
        assert_eq!(std::fs::read_to_string(&gone).unwrap(), "{}");
    }
}
