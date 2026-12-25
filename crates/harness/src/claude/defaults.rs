//! The defaults Claude Code saves when `/model` or `/effort` is typed at its terminal
//! (EXP-20261222-e14df0, RUN-20261222-e5n60a): "saved as your default for new sessions", the `model` and
//! `effortLevel` of its `settings.json`. A switch typed for one session reads them before and puts them
//! back after (ADR-0093), or what the person has set since, value by value, so the person's own layout
//! and key order stay as they were.

use serde_json::Value;

use crate::Typed;

fn object(text: &str) -> Option<serde_json::Map<String, Value>> {
    serde_json::from_str(if text.is_empty() { "{}" } else { text }).ok()
}

/// Whether `value` is what Claude Code saves under `key` for what was `typed`: that, or the model an
/// alias stands for, which has the alias in its name; for `default` none at all.
fn is_typed(key: &str, typed: &str, value: Option<&Value>) -> bool {
    // Without a window's size, `opus` of `opus[1m]`.
    let alias = typed.split('[').next().unwrap_or_default();
    match value.map(|v| v.as_str().unwrap_or_default()) {
        None => typed == "default",
        Some(v) => v == typed || key == "model" && v.starts_with("claude-") && v.contains(alias),
    }
}

/// The last text of `since` with the person's own defaults where what was `typed` stands: those of
/// `before`, or the last others there were since. A key that was not typed is not touched. `None` when
/// nothing is to be written, or a text that counts is not a JSON object. An empty `before` is a file
/// that was not there.
pub fn restored(before: &str, since: &[String], typed: &[Typed]) -> Option<String> {
    let before = object(before)?;
    let last = since.last()?;
    let now = object(last)?;
    let since: Vec<_> = since.iter().filter_map(|text| object(text)).collect();
    let mut text = last.clone();
    for (key, typed) in typed {
        let theirs = since.iter().map(|o| o.get(*key)).rfind(|v| !is_typed(key, typed, *v));
        let (theirs, is) = (theirs.unwrap_or(before.get(*key)), now.get(*key));
        if is != theirs && is_typed(key, typed, is) {
            text = put(&text, key, theirs)?;
        }
    }
    (text != *last).then_some(text)
}

/// Whether the model typed, if one was, has been saved. An effort is not waited for: it is not saved
/// there by every version (RUN-20261222-ebmn40).
pub fn saved(before: &str, since: &[String], typed: &[Typed]) -> bool {
    let Some((key, typed)) = typed.iter().find(|(key, _)| *key == "model") else { return true };
    let Some(before) = object(before) else { return true };
    let was = before.get(*key);
    let is = |v: Option<&Value>| v.is_some_and(|v| *v == typed.as_str());
    // The person's own may be the same model by another name.
    is(was)
        || since.iter().filter_map(|text| object(text)).any(|o| {
            let v = o.get(*key);
            is(v) || v != was && is_typed(key, typed, v)
        })
}

/// `text`, a JSON object, with its top-level `key` set to `value`, or removed for `None`;
/// `None` when the result would not be the object meant.
fn put(text: &str, key: &str, value: Option<&Value>) -> Option<String> {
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

    /// The file after a switch to `model` and `low`, with `since` written meanwhile.
    fn switched(before: &str, model: &str, since: &[&str]) -> Option<String> {
        let typed = [("model", model), ("effortLevel", "low")].into_iter().filter(|(_, v)| !v.is_empty());
        let typed: Vec<_> = typed.map(|(k, v)| (k, v.to_string())).collect();
        restored(before, &since.iter().map(|t| t.to_string()).collect::<Vec<_>>(), &typed)
    }

    #[test]
    fn a_switch_leaves_the_defaults_as_they_were() {
        let before = "{\n  \"model\": \"opus\",\n  \"env\": {}\n}\n";
        // What Claude Code does on `/model claude-sonnet-5-6` and `/effort low`.
        let model = "{\n  \"model\": \"claude-sonnet-5-6\",\n  \"env\": {}\n}\n";
        let both = "{\n  \"model\": \"claude-sonnet-5-6\",\n  \"env\": {},\n  \"effortLevel\": \"low\"\n}\n";
        assert_eq!(switched(before, "claude-sonnet-5-6", &[model, both]).as_deref(), Some(before));
        // An alias it saves as something else, and a text read while it was written.
        assert_eq!(switched(before, "sonnet", &["{\n  \"mod", both]).as_deref(), Some(before));
        let long = both.replace("5-6", "5-6[1m]");
        assert_eq!(switched(before, "sonnet[1m]", &[&long]).as_deref(), Some(before));
        assert!(switched(before, "default", &["{\n  \"env\": {}\n}\n"]).unwrap().contains("opus"));
        assert_eq!(switched(before, "sonnet", &[]), None, "nothing to write");
        assert_eq!(switched(before, "sonnet", &[both, before]), None);
        // No file before: nothing to put back but what Claude Code added.
        assert_eq!(switched("", "haiku", &["{\"model\": \"haiku\"}"]).as_deref(), Some("{}"));
        assert_eq!(switched("{not json", "sonnet", &[both]), None);
    }

    #[test]
    fn a_default_the_person_sets_meanwhile_is_theirs() {
        let before = r#"{"model": "opus"}"#;
        let (ours, theirs) = (r#"{"model": "haiku"}"#, r#"{"model": "sonnet"}"#);
        assert_eq!(switched(before, "haiku", &[ours, theirs]), None);
        // Set before Claude Code saves the switch's, or when it saves none, it is theirs too.
        assert_eq!(switched(before, "haiku", &[theirs]), None);
        assert_eq!(switched(before, "haiku", &[theirs, ours]).as_deref(), Some(theirs));
        assert_eq!(switched(before, "haiku", &[theirs, r#"{"model": "claude-haiku-4-5"}"#]).as_deref(), Some(theirs));
        // An effort is not saved there by 2.1.354 (RUN-20261222-ebmn40): another than the one typed is
        // the person's.
        assert_eq!(switched(before, "haiku", &[r#"{"model": "opus", "effortLevel": "high"}"#]), None);
        // A key that was not typed is no business of the switch.
        assert_eq!(switched(before, "", &[theirs]), None);
    }

    #[test]
    fn a_model_is_saved_once_it_is_there_by_either_of_its_names() {
        let is = |before: &str, model: &str, since: &[&str]| {
            let since: Vec<String> = since.iter().map(|t| t.to_string()).collect();
            saved(before, &since, &[("model", model.to_string())])
        };
        let (opus, haiku) = (r#"{"model": "opus"}"#, r#"{"model": "claude-haiku-4-5"}"#);
        assert!(!is(opus, "haiku", &[]) && !is(opus, "haiku", &[r#"{"model": "sonnet"}"#]));
        assert!(is(opus, "haiku", &[haiku]) && is(opus, "opus", &[]) && is(opus, "default", &["{}"]));
        assert!(!is(haiku, "haiku", &[haiku]) && is(haiku, "haiku", &[r#"{"model": "haiku"}"#]));
        assert!(saved(opus, &[], &[("effortLevel", "low".to_string())]));
    }
}
