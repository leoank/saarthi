//! The menu at a `/` in the box of a session: whether it is there, what is in it and what picking one puts into the box
//! (ADR-0119). For the terminal and the app alike.

use saarthi_client::v2::{self, CommandKind as Kind};

use crate::asked::{shown_name, shows_whole};

/// Whose a command is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, uniffi::Enum)]
pub enum CommandOf {
    Project,
    Person,
    Extension,
    /// A prompt of an MCP server's.
    Server,
    /// The agent's own.
    Agent,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CommandInfo {
    /// Without the slash.
    pub name: String,
    /// One line; empty where nobody says.
    pub description: String,
    /// What it takes after its name, as `<level>`; empty where it takes nothing or nobody says.
    pub hint: String,
    pub of: CommandOf,
}

/// The commands of a session as it said them a moment ago.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct CommandList {
    pub commands: Vec<CommandInfo>,
    /// Why there is none, in words; empty where there is a list. There is no menu then.
    pub unlisted: String,
}

impl From<v2::CommandsResponse> for CommandList {
    fn from(got: v2::CommandsResponse) -> Self {
        let of = |c: &v2::SlashCommand| match c.kind() {
            Kind::Agent => CommandOf::Agent,
            Kind::Project => CommandOf::Project,
            Kind::Person => CommandOf::Person,
            Kind::Server => CommandOf::Server,
            Kind::Extension | Kind::Unspecified => CommandOf::Extension,
        };
        // One whose name does not show whole would be sent as another than it looks.
        let commands = got.commands.into_iter().filter(|c| shows_whole(&c.name)).map(|c| CommandInfo {
            of: of(&c),
            description: shown_name(&c.description),
            hint: shown_name(&c.hint),
            name: c.name,
        });
        Self { commands: commands.collect(), unlisted: got.unlisted }
    }
}

/// What is typed of a command's name while the box has nothing else in it: a slash at its very beginning, and no blank and no
/// second slash after it, as a path has. None for a text that wants no menu.
#[uniffi::export]
pub fn command_typed(text: &str) -> Option<String> {
    let name = text.strip_prefix('/')?;
    (!name.contains('/') && !name.contains(char::is_whitespace)).then(|| name.to_string())
}

/// How far a name is from what was typed in small letters; the last is somewhere in its middle.
const ANYWHERE: u8 = 3;

fn rank(name: &str, typed: &str) -> Option<u8> {
    let name = name.to_lowercase();
    let part = || name.split([':', '-', '_', '.']).any(|p| p.starts_with(typed));
    match () {
        _ if name == typed => Some(0),
        _ if name.starts_with(typed) => Some(1),
        _ if part() => Some(2),
        _ if name.contains(typed) => Some(ANYWHERE),
        _ => None,
    }
}

/// The lines of the menu for what is in the box, the best first; none where there is no menu.
#[uniffi::export]
pub fn command_menu(commands: Vec<CommandInfo>, text: &str) -> Vec<CommandInfo> {
    let Some(typed) = command_typed(text).map(|t| t.to_lowercase()) else { return Vec::new() };
    let mut all: Vec<_> = commands.into_iter().filter_map(|c| Some((rank(&c.name, &typed)?, c))).collect();
    all.sort_by(|(a, x), (b, y)| (a, x.of, &x.name).cmp(&(b, y.of, &y.name)));
    all.into_iter().map(|(_, c)| c).collect()
}

/// Whether what is in the box may be meant for this one: its name begins so, or a part of it does (`/mine` for `skill:mine`).
/// Where it is only somewhere in the middle, nobody who sends the box asked for it.
#[uniffi::export]
pub fn command_begins(command: &CommandInfo, text: &str) -> bool {
    command_typed(text).is_some_and(|typed| rank(&command.name, &typed.to_lowercase()).is_some_and(|r| r < ANYWHERE))
}

/// What the box has once one is picked, with the cursor at its end. Nothing is sent by that.
#[uniffi::export]
pub fn command_picked(command: &CommandInfo) -> String {
    format!("/{}{}", command.name, if command.hint.is_empty() { "" } else { " " })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<CommandInfo> {
        let of = |kind: Kind, name: &str, hint: &str| v2::SlashCommand {
            name: name.into(),
            description: format!("About {name}\n"),
            hint: hint.into(),
            kind: kind.into(),
        };
        let commands = vec![
            of(Kind::Agent, "compact", "<optional custom summarization instructions>"),
            of(Kind::Agent, "context", ""),
            of(Kind::Agent, "config", "key=value"),
            of(Kind::Agent, "code-review", ""),
            of(Kind::Agent, "security-review", ""),
            of(Kind::Agent, "run", ""),
            of(Kind::Agent, "run-skill-generator", ""),
            of(Kind::Person, "skill:mine", ""),
            of(Kind::Project, "review", "[what]"),
            of(Kind::Server, "mcp__notes__recall", ""),
            of(Kind::Extension, "yajna:project", ""),
            of(Kind::Person, "r\u{200d}un", ""),
        ];
        let list: CommandList = v2::CommandsResponse { commands, ..Default::default() }.into();
        list.commands
    }

    fn menu(text: &str) -> Vec<String> {
        command_menu(list(), text).into_iter().map(|c| c.name).collect()
    }

    #[test]
    fn a_menu_is_there_while_one_name_is_typed_at_the_very_beginning() {
        for (text, typed) in [("/", Some("")), ("/co", Some("co")), ("/skill:m", Some("skill:m"))] {
            assert_eq!(command_typed(text).as_deref(), typed, "{text:?}");
        }
        for text in ["", "co", " /co", "say /co", "/compact ", "/compact keep", "/etc/hosts", "//", "/co\n", "a\n/co"] {
            assert_eq!(command_typed(text), None, "{text:?}");
            assert!(menu(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn the_nearest_name_is_first_and_among_equals_what_is_ones_own() {
        assert_eq!(menu("/")[..4], ["review", "skill:mine", "yajna:project", "mcp__notes__recall"]);
        assert_eq!(menu("/").len(), 11, "one whose name does not show whole is not there");
        assert_eq!(menu("/run"), ["run", "run-skill-generator"]);
        assert_eq!(menu("/co"), ["code-review", "compact", "config", "context"]);
        assert_eq!(menu("/REV"), ["review", "code-review", "security-review"]);
        assert_eq!(menu("/mine"), ["skill:mine"], "though Pi has a word before it");
        assert_eq!(menu("/recall"), ["mcp__notes__recall"]);
        assert_eq!(menu("/onte"), ["context"]);
        assert!(menu("/nosuchthing").is_empty());
    }

    #[test]
    fn one_is_meant_where_its_name_or_a_part_of_it_begins_so() {
        let first = |text: &str| command_begins(&command_menu(list(), text)[0], text);
        for text in ["/", "/comp", "/COMPACT", "/mine", "/rec", "/skill:m"] {
            assert!(first(text), "{text}");
        }
        assert!(!first("/onte") && !first("/ine") && !command_begins(&list()[0], "say /comp"));
    }

    #[test]
    fn a_picked_one_is_its_name_and_a_blank_where_words_come_after_it() {
        let picked = |text: &str| command_picked(&command_menu(list(), text)[0]);
        assert_eq!((picked("/comp").as_str(), picked("/contex").as_str()), ("/compact ", "/context"));
        assert_eq!(command_typed(&picked("/comp")), None, "the menu goes with the blank");
        assert_eq!(list()[0].description, "About compact\\n");
    }
}
