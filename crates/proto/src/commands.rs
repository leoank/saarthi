//! What is told of a session's commands. Whoever wrote their files wrote their names and what they say, so all of it is brought to
//! one form before anybody is shown it (ADR-0119).

use tonic::Status;

use crate::control::v2::{CommandKind, CommandsResponse, SlashCommand, failure::Why};
use crate::failure;
use crate::written::{hidden, unseen};

/// How many are told, and how many letters of each.
const MOST: usize = 500;
const NAME: usize = 100;
const HINT: usize = 100;
const DESCRIPTION: usize = 200;

fn line(text: &str, most: usize) -> String {
    let shown: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !hidden(*c)).collect();
    shown.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

/// A name is one word in which everything shows, or there is no such command; the rest is a line each. The agent's own are told
/// however many files a project has.
pub fn plain(mut commands: Vec<SlashCommand>) -> CommandsResponse {
    let named = |c: &SlashCommand| {
        // The last is braille with no dot.
        let odd = |c: char| {
            c.is_whitespace()
                || hidden(c)
                || unseen(c)
                || matches!(c, '\u{2800}' | '/' | '\\' | '"' | '\'' | '`' | '<' | '>')
        };
        !c.name.is_empty() && c.name.chars().count() <= NAME && !c.name.contains(odd)
    };
    let one = |c: SlashCommand| SlashCommand {
        description: line(&c.description, DESCRIPTION),
        hint: line(&c.hint, HINT),
        ..c
    };
    commands.sort_by_key(|c| c.kind() != CommandKind::Agent);
    CommandsResponse {
        commands: commands.into_iter().filter(named).take(MOST).map(one).collect(),
        ..Default::default()
    }
}

/// The answer of whoever was asked: that one cannot say, or runs no more, is none.
#[allow(clippy::result_large_err)]
pub fn told(said: Result<Vec<SlashCommand>, Status>) -> Result<CommandsResponse, Status> {
    match said {
        Ok(all) => Ok(plain(all)),
        Err(e) if matches!(failure::why(&e), Some(Why::Unsupported(_) | Why::State(_))) => Ok(unlisted(e.message())),
        Err(e) => Err(e),
    }
}

/// None, and why.
pub fn unlisted(why: &str) -> CommandsResponse {
    CommandsResponse { unlisted: why.into(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_file_says_of_a_command_is_a_word_and_a_line() {
        let of = |name: &str, description: &str| SlashCommand {
            name: name.into(),
            description: description.into(),
            hint: format!("{description}{description}"),
            ..Default::default()
        };
        let odd = [
            "",
            "a b",
            "a\nb",
            "a/b",
            "../x",
            "a\u{202e}b",
            "a\u{34f}b",
            "a\u{fe0f}b",
            "a\u{200d}b",
            "a\u{2800}b",
            "a\u{1b}[31m",
            "'x'",
            &"x".repeat(101),
        ];
        let all = odd.iter().map(|n| of(n, "")).chain([
            of("skill:mine", " two\n lines\u{1b}[31m of\u{202e}\u{200b} it\u{7} "),
            of("नमस्ते", &"long ".repeat(200)),
            of("mcp__my_notes_of-x__recall", ""),
        ]);
        let told = plain(all.collect()).commands;
        let names: Vec<_> = told.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["skill:mine", "नमस्ते", "mcp__my_notes_of-x__recall"]);
        assert_eq!(told[0].description, "two lines[31m of it");
        assert_eq!((told[1].description.chars().count(), told[1].hint.chars().count()), (200, 100));
        let mut many = vec![of("x", ""); 1000];
        many.push(SlashCommand { kind: CommandKind::Agent.into(), ..of("compact", "") });
        let told = plain(many).commands;
        assert_eq!((told.len(), told[0].name.as_str()), (500, "compact"));
    }
}
