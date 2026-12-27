//! What a harness goes by of a folder that it works in, without a word of its person's: what those trust who trust the folder
//! (ADR-0114). A harness that goes by nothing of the kind has no [`Follows`].

use std::path::{Path, PathBuf};

use crate::Files;

/// Where a session is.
#[derive(Debug, Clone, Copy)]
pub struct Ground<'a> {
    pub cwd: &'a Path,
    /// The root of the checkout that has it; `cwd` itself outside of one.
    pub top: &'a Path,
    /// The root of its repository, which for a worktree is another directory than `top`.
    pub root: &'a Path,
}

impl<'a> Ground<'a> {
    /// The directories from the checkout's root down to where the session is.
    pub fn levels(&self) -> Vec<&'a Path> {
        let mut all: Vec<_> = self.cwd.ancestors().take_while(|d| d.starts_with(self.top)).collect();
        all.reverse();
        all
    }
}

pub trait Follows: Send + Sync {
    /// The files that have a session there run something or go by something, with what each says.
    fn says(&self, at: &Ground, files: &dyn Files) -> Vec<Says>;

    /// What else a session does not have where the folder is not trusted, in a person's words.
    fn lacks(&self, at: &Ground, files: &dyn Files) -> Vec<String>;

    /// Which of these directories the person trusts in the harness itself, whose own directory is `config`.
    fn trusted<'a>(&self, places: &'a [PathBuf], config: &Path, files: &dyn Files) -> Option<&'a PathBuf>;
}

/// What one file says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Says {
    pub file: PathBuf,
    /// The part of it that a trust is of, empty for none. `None` for one that cannot be read whole, which nobody can have
    /// trusted.
    pub counts: Option<String>,
    /// The repository says where the harness's requests go, what they carry of a login, or whom the conversation is told besides.
    /// That its person trusted the folder in the harness itself is no word on that: it may have come since.
    pub way: bool,
    pub runs: Vec<Runs>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Runs {
    pub kind: Kind,
    /// When a hook runs, what a server is called, which setting.
    pub name: String,
    /// The command or the address; of variables their names.
    pub what: String,
    /// The words of its command: those that are files of the folder's are trusted with it.
    pub words: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Hook,
    Server,
    /// A command that gives a key or a header.
    Helper,
    Variables,
    /// Tools that run without asking.
    Rules,
    Plugin,
    /// A setting that runs nothing by itself.
    #[default]
    Setting,
}

impl Kind {
    /// So many of them, for a person.
    pub fn counted(self, n: usize) -> String {
        let one = match self {
            Self::Hook => "hook",
            Self::Server => "server",
            Self::Helper => "helper command",
            Self::Variables => return "its variables".into(),
            Self::Rules => return "its rules for tools".into(),
            Self::Plugin => "plugin",
            Self::Setting => "setting",
        };
        counted(n, one)
    }
}

/// `1 hook`, `2 hooks`.
pub fn counted(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
