//! The models a session can be started on or switched to (ADR-0093): Claude Code's default,
//! its aliases, and every active model of an account as the hub lists them from the Models
//! API, each with the efforts it takes. The TUI and the app build their pickers from these.

use saarthi_client::v2::{self, Model};

use crate::harnesses::CLAUDE;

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
    /// Tokens that it reads; 0 where nobody said.
    pub context: u64,
}

impl From<Model> for ModelInfo {
    fn from(m: Model) -> Self {
        Self { id: m.id, display_name: m.name, line: m.line, efforts: m.efforts, context: m.context }
    }
}

/// What there is to pick from, for a start or a session, and whose it is.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct ModelList {
    /// The picker's lines, the default first, with the one that it is now where that is known.
    pub choices: Vec<ModelChoice>,
    /// The account's name; empty for the machine's own login.
    pub account: String,
    /// Why there is no list, in words; empty where there is one. Say it, and offer a field to type a name in.
    pub unlisted: String,
}

/// The lines for an agent's models: Claude Code's with its aliases, another's as it names them.
pub(crate) fn list(harness: &str, got: v2::ModelsResponse) -> ModelList {
    let account = if got.account == "local" { String::new() } else { got.account };
    let models: Vec<ModelInfo> = got.models.into_iter().map(Into::into).collect();
    if matches!(harness, "" | CLAUDE) {
        // Its aliases go everywhere, also where nobody has a list.
        let mut choices = model_choices(models);
        if !got.usual.is_empty() {
            choices[0].detail = got.usual;
        }
        return ModelList { choices, account, unlisted: got.unlisted };
    }
    let mut agent = crate::harnesses::harness_word(harness);
    agent[..1].make_ascii_uppercase();
    let usual = models.iter().find(|m| m.id == got.usual);
    let whose = match (account.as_str(), got.usual.as_str()) {
        (_, "") => format!("{}'s own", agent),
        ("", usual) => format!("{}'s own: {usual}", agent),
        (account, usual) => format!("{account}'s: {usual}"),
    };
    let efforts = usual.map(|m| m.efforts.clone()).unwrap_or_default();
    let mut choices = vec![ModelChoice { value: String::new(), label: "Default".into(), detail: whose, efforts }];
    choices.extend(models.into_iter().map(|m| ModelChoice {
        label: if m.display_name.is_empty() { m.id.clone() } else { m.display_name },
        detail: m.id.clone(),
        value: m.id,
        efforts: m.efforts,
    }));
    ModelList { choices, account, unlisted: got.unlisted }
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
            context: 0,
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

    /// What the owner met on 2026-12-28: a start of Pi with nobody told which model that takes, beside Claude's list.
    #[test]
    fn an_agents_own_models_are_said_with_the_one_that_it_takes() {
        let model = |id: &str, efforts: &[&str]| Model {
            id: id.into(),
            efforts: efforts.iter().map(|e| e.to_string()).collect(),
            ..Default::default()
        };
        let own = v2::ModelsResponse {
            account: "local".into(),
            models: vec![model("lmstudio/google/gemma-4-e4b", &[]), model("qwen/qwen4-35b-a3b", &["off", "high"])],
            usual: "lmstudio/google/gemma-4-e4b".into(),
            ..Default::default()
        };
        let l = list("pi", own.clone());
        assert_eq!((l.account.as_str(), l.unlisted.as_str(), l.choices.len()), ("", "", 3));
        assert_eq!(
            (l.choices[0].value.as_str(), l.choices[0].detail.as_str()),
            ("", "Pi's own: lmstudio/google/gemma-4-e4b")
        );
        assert!(l.choices[0].efforts.is_empty() && l.choices[2].efforts == ["off", "high"]);
        let l = list("pi", v2::ModelsResponse { account: "mine".into(), usual: "qwen/qwen4-35b-a3b".into(), ..own });
        assert_eq!(l.choices[0].detail, "mine's: qwen/qwen4-35b-a3b");
        // Where nobody can say there is none of Claude's in it, and of Claude Code its aliases.
        let none = v2::ModelsResponse { unlisted: "it is old".into(), ..Default::default() };
        let l = list("pi", none.clone());
        assert_eq!((l.choices.len(), l.choices[0].detail.as_str(), l.unlisted.as_str()), (1, "Pi's own", "it is old"));
        assert_eq!(list("claude-code", none).choices[1].value, "fable");
    }

    #[test]
    fn without_a_list_the_aliases_and_every_effort() {
        let c = model_choices(Vec::new());
        let values: Vec<&str> = c.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(values, ["", "fable", "opus", "sonnet", "haiku"]);
        assert!(c.iter().all(|c| c.efforts.len() == 5));
    }
}
