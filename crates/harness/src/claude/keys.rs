//! What a person would type at Claude Code's terminal for each thing asked of a session there. The
//! screen is never read: the pauses let it draw between steps.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use super::{Claude, EFFORTS, defaults};
use crate::{Edit, Intent, Invocation, Keep, Keys, Question, Step, Terminal, View};

/// What Shift+Tab cycles through, in order; bypass is not in it unless the session was started with it
/// (EXP-20261209-m72qhj).
pub const CYCLE: [&str; 4] = ["acceptEdits", "plan", "auto", "default"];
const SHIFT_TAB: &str = "\x1b[Z";

/// The interrupt EXP-20261016-rq1403 found to work: Escape stops the turn, Claude Code then refills the
/// input box with the interrupted prompt, Ctrl-U empties it, and a follow-up is typed.
const AFTER_ESCAPE: Duration = Duration::from_secs(2);
const AFTER_CLEAR: Duration = Duration::from_secs(1);
/// After a typed `/model`, the wait before the Enter that confirms "Switch model?", and before the next
/// command; Claude Code saves its defaults by then.
const AFTER_SWITCH: Duration = Duration::from_millis(1500);

fn press(keys: &str) -> Step {
    Step::Press { keys: keys.into(), times: 1 }
}

impl Terminal for Claude {
    /// It runs in auto unless the arguments choose a mode ([[EXP-20261114-d82rcz]]). The model is set beneath
    /// `--model` and `/model` (ADR-0079, EXP-20261124-gfp268), and not over one the environment names.
    fn launch(&self, args: &[String], model: &str, env: &dyn Fn(&str) -> Option<String>) -> Invocation {
        let chosen = args.iter().any(|a| {
            a.starts_with("--permission-mode=")
                || ["--permission-mode", "--dangerously-skip-permissions", "--allow-dangerously-skip-permissions"]
                    .contains(&a.as_str())
        });
        let auto = if chosen { Vec::new() } else { vec!["--permission-mode".into(), "auto".into()] };
        let model = (!model.is_empty() && env(MODEL).is_none()).then(|| (MODEL.into(), model.into()));
        Invocation { args: auto, env: model.into_iter().collect(), ..Default::default() }
    }

    /// Interactive claude asks for a theme and then how to sign in on a machine whose home was wiped, though
    /// the account's token is in its environment. Headless sessions never ask.
    fn set_up(&self) -> Option<Edit> {
        Some(Edit { file: ".claude.json", edited: onboarded })
    }

    fn keys(&self, intent: Intent, now: &View) -> Result<Keys, String> {
        Ok(match intent {
            Intent::Prompt(text) => Keys { steps: vec![Step::Submit(text.into())], ..Default::default() },
            Intent::Interrupt { then } => {
                let mut steps = vec![press("\x1b"), Step::Pause(AFTER_ESCAPE), press("\x15")];
                if let Some(text) = then.filter(|t| !t.is_empty()) {
                    steps.extend([Step::Pause(AFTER_CLEAR), Step::Submit(text.into())]);
                }
                Keys { steps, ..Default::default() }
            }
            Intent::Model { model, effort } => switch(model, effort),
            Intent::Mode(to) => match presses(now.mode, to)? {
                0 => Keys::default(),
                times => Keys {
                    steps: vec![Step::Press { keys: SHIFT_TAB.into(), times }],
                    note: "switching at its terminal: its next prompt confirms the mode",
                    ..Default::default()
                },
            },
            Intent::Answers(answers) => Keys {
                steps: dialog(now.open, answers)?.iter().map(|k| press(k)).collect(),
                note: "typed into its terminal's dialog",
                ..Default::default()
            },
        })
    }

    /// A control character is a key there: shift-tab changes the mode and ctrl-u empties the box. So is a carriage
    /// return, which sends what stands before it, and a tab, which completes a command and is else lost. A backslash at
    /// the end makes the Enter a new line.
    fn typed(&self, prompt: &str) -> Result<String, String> {
        let prompt = prompt.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ");
        if let Some(c) = prompt.chars().find(|c| c.is_control() && *c != '\n') {
            return Err(format!(
                "a prompt for a session at a terminal is typed there, and this one has a control character ({:#04x}), \
                 which is a key and no text: take it out",
                u32::from(c)
            ));
        }
        let mut out = String::with_capacity(prompt.len());
        for c in prompt.chars() {
            // What joins the parts of an emoji or the letters of a word stays.
            let joins = matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0020}'..='\u{e007f}');
            let to = out.chars().next_back();
            let keycap = c == '\u{fe0f}' && to.is_some_and(|p| p.is_ascii_digit() || "#*".contains(p));
            if !unseen(c) || joins && to.is_some_and(|p| !p.is_ascii()) || keycap {
                out.push(c);
            }
        }
        if out.ends_with('\\') {
            out.push(' ');
        }
        Ok(out)
    }
}

/// Whether nobody sees that a character is there. Claude Code takes such a one out of its box, and of some of them
/// asks to look the prompt over again: it then stands there, and the next is typed behind it ([[RUN-20261229-4d9kmr]]).
pub(super) fn unseen(c: char) -> bool {
    matches!(u32::from(c), 0xAD | 0x34F | 0x61C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F
        | 0x2028..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFFB
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

const MODEL: &str = "ANTHROPIC_MODEL";

fn onboarded(now: &str) -> Option<String> {
    // One that claude would not read either is not ours to repair.
    let mut doc: Value = serde_json::from_str(if now.is_empty() { "{}" } else { now }).ok()?;
    let done = doc.as_object_mut()?.insert("hasCompletedOnboarding".into(), true.into());
    if done == Some(Value::Bool(true)) { None } else { serde_json::to_string_pretty(&doc).ok() }
}

/// `/model`, an Enter after a pause, which takes "Switch model?" when Claude Code asks (after a first
/// turn) and does nothing when it does not, then `/effort` (EXP-20261222-e14df0, RUN-20261222-ebmn40).
/// Claude Code saves both as the person's default for new sessions, which is put back.
fn switch(model: &str, effort: &str) -> Keys {
    let mut steps = Vec::new();
    if !model.is_empty() {
        steps.extend([Step::Submit(format!("/model {model}")), Step::Pause(AFTER_SWITCH), press("\r")]);
    }
    if !effort.is_empty() {
        if !steps.is_empty() {
            steps.push(Step::Pause(AFTER_SWITCH));
        }
        steps.push(Step::Submit(format!("/effort {effort}")));
    }
    if steps.is_empty() {
        return Keys::default();
    }
    steps.push(Step::Pause(AFTER_SWITCH));
    let typed = [("model", model), ("effortLevel", effort)].into_iter().filter(|(_, v)| !v.is_empty());
    let typed = typed.map(|(k, v)| (k, v.to_string())).collect();
    Keys {
        steps,
        keep: Some(Keep { file: "settings.json", typed, restored: defaults::restored, saved: defaults::saved }),
        note: "",
    }
}

/// A model as `/model` and `set_model` take it, an alias or an id, and nothing to type into a terminal
/// beyond that; with an effort Claude Code has.
pub(super) fn accepts(model: &str, effort: &str) -> bool {
    model.len() <= 64
        && model.chars().all(|c| c.is_ascii_alphanumeric() || "-_.[]".contains(c))
        && (effort.is_empty() || EFFORTS.contains(&effort))
}

/// How many Shift+Tab presses take a terminal session from mode `now` to `to`.
fn presses(now: &str, to: &str) -> Result<u32, String> {
    let at = |m: &str| CYCLE.iter().position(|c| *c == m);
    match (at(now), at(to)) {
        (_, None) => Err(format!("{to} cannot be reached at a terminal: start the session in it")),
        (None, _) if now.is_empty() => Err("its mode is not known yet: the node learns it at its next prompt".into()),
        (None, _) => Err(format!("from {now}, Shift+Tab does not cycle as usual: change it at its terminal")),
        (Some(a), Some(b)) => Ok(((b + CYCLE.len() - a) % CYCLE.len()) as u32),
    }
}

/// The keys that give `answers`, by question, to its question dialog as it opens (EXP-20261216-qbhtsh):
/// one string per step. A single-select's pick is its option's number, which moves on; words of the
/// person's own are the last option's number ("Type something else"), the words and Enter; a
/// multi-select's picks are their numbers, then → to move on. Enter submits at the end.
fn dialog(questions: &[Question], answers: &BTreeMap<String, Vec<String>>) -> Result<Vec<String>, String> {
    if questions.is_empty() {
        return Err("no question to answer".into());
    }
    let mut out = Vec::new();
    for q in questions {
        let text = &q.text;
        // the options, and "Type something else" after them, are picked by one digit each
        if q.options.len() + 1 > 9 {
            return Err(format!("{text:?} has more options than its keys can pick: answer it at its terminal"));
        }
        let picks = answers.get(text).filter(|a| !a.is_empty()).ok_or_else(|| format!("no answer to {text:?}"))?;
        let number = |label: &str| q.options.iter().position(|(l, _)| l == label).map(|i| (i + 1).to_string());
        if q.multi {
            for p in picks {
                out.push(number(p).ok_or_else(|| {
                    format!("{p:?} is not an option of {text:?}; words of your own there are answered at its terminal")
                })?);
            }
            out.push("\u{1b}[C".into());
        } else {
            let [pick] = picks.as_slice() else {
                return Err(format!("{text:?} takes one answer"));
            };
            match number(pick) {
                Some(n) => out.push(n),
                None => {
                    if pick.trim().is_empty() || pick.chars().any(char::is_control) {
                        return Err("an answer in your own words is one line of text".into());
                    }
                    out.extend([(q.options.len() + 1).to_string(), pick.clone(), "\r".into()]);
                }
            }
        }
    }
    // the Submit tab, its first choice "Submit answers"
    out.push("\r".into());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shift_tab_reaches_a_mode_by_the_cycle_and_names_what_it_cannot() {
        assert_eq!(presses("acceptEdits", "plan"), Ok(1));
        assert_eq!(presses("default", "acceptEdits"), Ok(1));
        assert_eq!(presses("plan", "default"), Ok(2));
        assert_eq!(presses("auto", "auto"), Ok(0));
        assert!(presses("", "plan").is_err());
        assert!(presses("plan", "bypassPermissions").is_err());
    }

    fn asked() -> Vec<Question> {
        let input = json!({"questions": [
            {"question": "Pick a fruit", "multiSelect": false, "options": [{"label": "Apple"}, {"label": "Banana"}, {"label": "Cherry"}]},
            {"question": "Pick colours", "multiSelect": true, "options": [{"label": "Red"}, {"label": "Green"}, {"label": "Blue"}]}
        ]});
        super::super::hooks::questions(&input)
    }

    fn answers(pairs: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        pairs.iter().map(|(q, a)| (q.to_string(), a.iter().map(|s| s.to_string()).collect())).collect()
    }

    /// The two rounds of EXP-20261216-qbhtsh, as the keys that gave them.
    #[test]
    fn answers_become_the_keys_the_dialog_took() {
        let k =
            dialog(&asked(), &answers(&[("Pick a fruit", &["Banana"]), ("Pick colours", &["Red", "Blue"])])).unwrap();
        assert_eq!(k, ["2", "1", "3", "\u{1b}[C", "\r"]);
        let k = dialog(&asked(), &answers(&[("Pick a fruit", &["Mango"]), ("Pick colours", &["Green"])])).unwrap();
        assert_eq!(k, ["4", "Mango", "\r", "2", "\u{1b}[C", "\r"]);
    }

    #[test]
    fn what_the_keys_cannot_give_is_refused() {
        assert!(dialog(&asked(), &answers(&[("Pick a fruit", &["Apple"])])).unwrap_err().contains("no answer to"));
        let own_multi =
            dialog(&asked(), &answers(&[("Pick a fruit", &["Apple"]), ("Pick colours", &["Teal"])])).unwrap_err();
        assert!(own_multi.contains("at its terminal"), "{own_multi}");
        assert!(dialog(&asked(), &answers(&[("Pick a fruit", &["a\nb"]), ("Pick colours", &["Red"])])).is_err());
    }

    #[test]
    fn it_starts_in_auto_unless_its_arguments_choose_a_mode_and_on_the_model_the_person_s_own_leaves() {
        let launch = |args: &[&str], env: Option<&str>| {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            Claude.launch(&args, "opus", &|_| env.map(String::from))
        };
        for args in [&[][..], &["--resume", "abc"]] {
            assert_eq!(launch(args, None).args, ["--permission-mode", "auto"]);
        }
        for chosen in ["--permission-mode", "--permission-mode=plan", "--dangerously-skip-permissions"] {
            assert!(launch(&[chosen], None).args.is_empty(), "{chosen}");
        }
        assert_eq!(launch(&[], None).env, [(MODEL.to_string(), "opus".to_string())]);
        assert!(launch(&[], Some("sonnet")).env.is_empty());
    }

    #[test]
    fn first_run_setup_is_marked_done_and_the_rest_kept() {
        let read = |now: &str| onboarded(now).map(|t| serde_json::from_str::<Value>(&t).unwrap());
        assert_eq!(read(""), Some(json!({"hasCompletedOnboarding": true})));
        let half = r#"{"projects": {"/w": {}}, "hasCompletedOnboarding": false}"#;
        assert_eq!(read(half), Some(json!({"projects": {"/w": {}}, "hasCompletedOnboarding": true})));
        assert_eq!(read(r#"{"hasCompletedOnboarding": true}"#), None);
        assert_eq!(read("not json"), None);
    }

    /// What each did there ([[RUN-20261229-4d9kmr]]).
    #[test]
    fn a_prompt_is_typed_as_text_and_as_no_keys() {
        for key in ["\x1b[Z", "abc\x15/plan", "a\x1b[201~\r!ls", "\x7f", "\u{85}/plan", "\u{9b}Z", "a\0"] {
            assert!(Claude.typed(key).unwrap_err().contains("control character"), "{key:?}");
        }
        for (prompt, typed) in [
            ("one\r\n\ttwo\rthree\n", "one\n    two\nthree\n"),
            ("/conf\tverbose=true", "/conf    verbose=true"),
            ("\u{feff}/pl\u{200b}an\u{202e}", "/plan"),
            ("/\u{fe0f}pl\u{200d}an", "/plan"),
            ("a path\\", "a path\\ "),
            (
                "👩\u{200d}👧 ❤\u{fe0f} 1\u{fe0f}\u{20e3} क्\u{200d}ष می\u{200c}خ",
                "👩\u{200d}👧 ❤\u{fe0f} 1\u{fe0f}\u{20e3} क्\u{200d}ष می\u{200c}خ",
            ),
            ("🏴\u{e0067}\u{e0062}\u{e007f}", "🏴\u{e0067}\u{e0062}\u{e007f}"),
        ] {
            assert_eq!(Claude.typed(prompt).unwrap(), typed, "{prompt:?}");
        }
    }

    #[test]
    fn an_interrupt_empties_the_box_it_refills_and_a_switch_keeps_the_settings() {
        let keys = |intent| Claude.keys(intent, &View::default()).unwrap();
        let k = keys(Intent::Interrupt { then: Some("go on") });
        let steps = [
            press("\x1b"),
            Step::Pause(AFTER_ESCAPE),
            press("\x15"),
            Step::Pause(AFTER_CLEAR),
            Step::Submit("go on".into()),
        ];
        assert_eq!((k.steps.as_slice(), k.keep.is_none()), (steps.as_slice(), true));
        let k = keys(Intent::Model { model: "opus", effort: "low" });
        assert_eq!(k.steps[0], Step::Submit("/model opus".into()));
        assert_eq!(k.steps[2], press("\r"), "for \"Switch model?\", when it asks");
        assert_eq!(k.steps[4], Step::Submit("/effort low".into()));
        let keep = k.keep.unwrap();
        assert_eq!((keep.file, keep.typed.len()), ("settings.json", 2));
        assert_eq!(keys(Intent::Model { model: "", effort: "" }), Keys::default());
        assert!(accepts("claude-opus-5-5[1m]", "") && !accepts("opus; rm", "") && !accepts("opus", "most"));
    }
}
