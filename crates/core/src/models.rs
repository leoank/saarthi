//! The models a session can be started on or switched to (ADR-0093): Claude Code's default,
//! its aliases, and every active model of an account as the hub lists them from the Models
//! API, each with the efforts it takes. The TUI and the app build their pickers from these.

use saarthi_proto::control::v1::Model;

/// Claude Code's efforts, `low` to `max`: what a model takes when nothing says otherwise.
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The aliases `--model` takes, in the order the pickers offer them.
const LINES: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

/// One model an account can use, as the hub lists it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ModelInfo {
    /// As `--model` takes it: `claude-opus-5-6`.
    pub id: String,
    /// "Claude Opus 5.6".
    pub display_name: String,
    /// `opus`, `sonnet`, `haiku`, `fable`: the alias that names this line's newest.
    pub line: String,
    /// The effort levels it takes; none when it takes none.
    pub efforts: Vec<String>,
}

impl From<Model> for ModelInfo {
    fn from(m: Model) -> Self {
        Self { id: m.id, display_name: m.display_name, line: m.line, efforts: m.efforts }
    }
}

/// One line of a model picker.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ModelChoice {
    /// What `--model`, `set_model` and `/model` take; empty for Claude Code's own default.
    pub value: String,
    /// "Opus (latest)", "Opus 5.6".
    pub label: String,
    /// What it names now: "Opus 5.6" beside an alias, the id beside a model.
    pub detail: String,
    /// The efforts it takes, `low` to `max`.
    pub efforts: Vec<String>,
}

/// A picker's lines (ADR-0093): Claude Code's default, each alias with the model it now
/// names, then `models` (newest first, as the hub lists them). Without a list, the aliases
/// and the five efforts, as the pickers had before.
#[uniffi::export]
pub fn model_choices(models: Vec<ModelInfo>) -> Vec<ModelChoice> {
    let all = || EFFORTS.iter().map(|e| e.to_string()).collect::<Vec<_>>();
    let mut out = vec![ModelChoice {
        value: String::new(),
        label: "Default".into(),
        detail: "Claude Code's own".into(),
        efforts: all(),
    }];
    for line in LINES {
        let newest = models.iter().find(|m| m.line == line);
        if !models.is_empty() && newest.is_none() {
            continue;
        }
        let mut label = line.to_string();
        label[..1].make_ascii_uppercase();
        out.push(ModelChoice {
            value: line.into(),
            label: format!("{label} (latest)"),
            detail: newest.map(|m| short(&m.display_name)).unwrap_or_default(),
            efforts: newest.map_or_else(all, |m| m.efforts.clone()),
        });
    }
    out.extend(models.iter().map(|m| ModelChoice {
        value: m.id.clone(),
        label: short(&m.display_name),
        detail: m.id.clone(),
        efforts: m.efforts.clone(),
    }));
    out
}

/// "Opus 5.6" for "Claude Opus 5.6".
fn short(name: &str) -> String {
    name.strip_prefix("Claude ").unwrap_or(name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, name: &str, line: &str, efforts: &[&str]) -> ModelInfo {
        ModelInfo {
            id: id.into(),
            display_name: name.into(),
            line: line.into(),
            efforts: efforts.iter().map(|e| e.to_string()).collect(),
        }
    }

    #[test]
    fn the_default_then_the_aliases_then_every_model() {
        let models = vec![
            m("claude-opus-5-6", "Claude Opus 5.6", "opus", &EFFORTS),
            m("claude-sonnet-5-6", "Claude Sonnet 5.6", "sonnet", &EFFORTS),
            m("claude-opus-5-5", "Claude Opus 5.5", "opus", &EFFORTS),
            m("claude-haiku-4-5-20251001", "Claude Haiku 4.5", "haiku", &[]),
        ];
        let c = model_choices(models);
        let lines: Vec<(&str, &str, &str)> =
            c.iter().map(|c| (c.value.as_str(), c.label.as_str(), c.detail.as_str())).collect();
        assert_eq!(
            lines,
            [
                ("", "Default", "Claude Code's own"),
                ("opus", "Opus (latest)", "Opus 5.6"),
                ("sonnet", "Sonnet (latest)", "Sonnet 5.6"),
                ("haiku", "Haiku (latest)", "Haiku 4.5"),
                ("claude-opus-5-6", "Opus 5.6", "claude-opus-5-6"),
                ("claude-sonnet-5-6", "Sonnet 5.6", "claude-sonnet-5-6"),
                ("claude-opus-5-5", "Opus 5.5", "claude-opus-5-5"),
                ("claude-haiku-4-5-20251001", "Haiku 4.5", "claude-haiku-4-5-20251001"),
            ],
            "no fable alias when the account has no fable model"
        );
        assert!(c[3].efforts.is_empty(), "an alias takes its newest model's efforts");
    }

    #[test]
    fn without_a_list_the_aliases_and_every_effort() {
        let c = model_choices(Vec::new());
        let values: Vec<&str> = c.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(values, ["", "fable", "opus", "sonnet", "haiku"]);
        assert!(c.iter().all(|c| c.efforts.len() == 5));
    }
}
