//! What the parts of code are, to be told apart by colour: shell commands by a reader of our own (`shell.rs`), all other languages
//! by `syntect` with the syntaxes of bat ([[EXP-20261228-2pjj6t]]). All of the text is there, in its order. It takes some
//! milliseconds a page, so it is not for where a screen is drawn: the text stands plain until this is there.

use std::sync::LazyLock;

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};

/// Few, as a page is to be calm: a theme has a colour for some of them, and the others are plain.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum CodePart {
    Plain,
    /// What a shell command runs: the first word of each, and of one that another runs (`sudo rm`).
    Program,
    /// `-x`, `--long`.
    Flag,
    Keyword,
    /// The name of what is made here: a function, a type.
    Name,
    /// In quotes, with them; and what a here-document has.
    Text,
    /// A number, `true`, a constant of the language.
    Number,
    /// `$HOME`, and a name that is given a value in a shell.
    Variable,
    /// What joins commands or leads their output: `|`, `&&`, `;`, `>`, `$(`.
    Joint,
    Comment,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CodeRun {
    pub text: String,
    pub part: CodePart,
}

/// More than these stays plain: nobody reads it for its colours, and a line made for it costs a third of a second.
const LETTERS: usize = 60_000;
const LINE: usize = 2_000;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// The scopes that make a part, the narrower first.
static PARTS: LazyLock<Vec<(Scope, CodePart)>> = LazyLock::new(|| {
    use CodePart::*;
    let parts = [
        ("comment", Comment),
        ("constant.character.escape", Text),
        ("string", Text),
        ("constant", Number),
        ("entity.name", Name),
        ("entity.other.attribute-name", Name),
        ("keyword.operator", Plain),
        ("keyword", Keyword),
        ("storage", Keyword),
        ("variable.language", Keyword),
    ];
    parts.iter().map(|(scope, part)| (Scope::new(scope).expect("a scope"), *part)).collect()
});

/// The part that the innermost scope of a kind says.
fn part(stack: &ScopeStack) -> CodePart {
    let of = |scope: &Scope| PARTS.iter().find(|(is, _)| is.is_prefix_of(*scope)).map(|(_, part)| *part);
    stack.as_slice().iter().rev().find_map(of).unwrap_or(CodePart::Plain)
}

fn is_shell(lang: &str) -> bool {
    matches!(lang, "sh" | "bash" | "zsh" | "fish" | "shell" | "console" | "shell-session")
}

fn push(out: &mut Vec<CodeRun>, text: &str, part: CodePart) {
    match out.last_mut() {
        Some(last) if last.part == part => last.text.push_str(text),
        _ if text.is_empty() => {}
        _ => out.push(CodeRun { text: text.into(), part }),
    }
}

/// `text` in its parts, by `lang`: what a fence names (`rust`), or a file's name or ending. Together they are the text, letter
/// for letter; of a language that is not known, and of what is too long, it is one plain run.
#[uniffi::export]
pub fn code_runs(text: String, lang: String) -> Vec<CodeRun> {
    let lang = lang.trim().rsplit('/').next().unwrap_or_default().split([',', ' ', '{']).next().unwrap_or_default();
    let ending = lang.rsplit('.').next().unwrap_or_default().to_lowercase();
    let mut out = Vec::new();
    if text.len() > LETTERS || ending.is_empty() || text.lines().any(|l| l.len() > LINE) {
        push(&mut out, &text, CodePart::Plain);
        return out;
    }
    if is_shell(&ending) {
        return crate::shell::runs(&text);
    }
    let by_name = SYNTAXES.find_syntax_by_token(lang).or_else(|| SYNTAXES.find_syntax_by_token(&ending));
    let Some(syntax) = by_name else {
        push(&mut out, &text, CodePart::Plain);
        return out;
    };
    let (mut state, mut stack) = (ParseState::new(syntax), ScopeStack::new());
    for line in text.split_inclusive('\n') {
        let mut at = 0;
        for (upto, op) in state.parse_line(line, &SYNTAXES).unwrap_or_default() {
            push(&mut out, &line[at..upto], part(&stack));
            at = upto;
            let _ = stack.apply(&op);
        }
        push(&mut out, &line[at..], part(&stack));
    }
    out
}

/// A shell command in its parts, however long it is: it is read before it is allowed.
#[uniffi::export]
pub fn command_runs(command: String) -> Vec<CodeRun> {
    crate::shell::runs(&command)
}

#[cfg(test)]
mod tests {
    use super::CodePart::*;
    use super::*;

    fn of(text: &str, lang: &str, part: CodePart) -> Vec<String> {
        let runs = code_runs(text.into(), lang.into());
        assert_eq!(runs.iter().map(|r| r.text.as_str()).collect::<String>(), text, "{lang}");
        runs.into_iter().filter(|r| r.part == part).map(|r| r.text.trim().to_string()).collect()
    }

    #[test]
    fn a_languages_parts_are_told_by_its_name_or_a_files() {
        let rust = "/// why\npub fn read(n: u32) -> bool {\n    let s = \"a\\n\"; // so\n    n == 12\n}\n";
        for lang in ["rust", "rs", "src/queue.rs", "rust,ignore"] {
            assert_eq!(of(rust, lang, Name), ["read"], "{lang}");
            assert_eq!(of(rust, lang, Text), ["\"a\\n\""], "{lang}");
            assert_eq!(of(rust, lang, Number), ["12"], "{lang}");
            assert_eq!(of(rust, lang, Comment), ["/// why", "// so"], "{lang}");
            assert_eq!(of(rust, lang, Keyword), ["pub", "fn", "u32", "bool", "let"], "{lang}");
        }
        assert_eq!(of("def f(x):\n    return 'a'\n", "python", Text), ["'a'"]);
        assert_eq!(of("FROM x\n# y\n", "deploy/Dockerfile", Comment), ["# y"]);
        for lang in ["kt", "nix", "toml", "ts", "tsx", "json", "yaml", "proto", "sql", "go", "swift", "css"] {
            assert!(SYNTAXES.find_syntax_by_token(lang).is_some(), "{lang}");
        }
        assert_eq!(of("ls | wc -l", "sh", Program), ["ls", "wc"]);
    }

    #[test]
    fn what_is_not_known_or_too_long_is_plain_and_whole() {
        for (text, lang) in
            [("a | b", ""), ("x", "no-such"), (&*"a".repeat(3_000), "rs"), (&*"a\n".repeat(40_000), "rs")]
        {
            assert_eq!(of(text, lang, Plain).len(), 1, "{lang}");
        }
        assert_eq!(code_runs(String::new(), "rs".into()), []);
        // Cut anywhere, as it is written, and in every script.
        let text = "fn a() { \"क्षेत्र\" /* é";
        (0..text.len()).filter(|n| text.is_char_boundary(*n)).for_each(|n| drop(of(&text[..n], "rs", Plain)));
        assert!(command_runs("x".repeat(100_000)).len() == 1);
    }
}
