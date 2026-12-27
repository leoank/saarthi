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
    /// Outside of a checkout the directories above `cwd`, up to the person's home and without that.
    pub above: &'a [&'a Path],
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
    /// What a session there goes by.
    fn says(&self, at: &Ground, files: &dyn Files) -> Said;

    /// Which of these directories the person trusts in the harness itself, whose own directory is `config`.
    fn trusted<'a>(&self, places: &'a [PathBuf], config: &Path, files: &dyn Files) -> Option<&'a PathBuf>;
}

/// What a harness goes by of a folder.
#[derive(Debug, Default)]
pub struct Said {
    /// Each file that may have a session run something or go by something. One that is not known to run nothing is one.
    pub files: Vec<Says>,
    /// What else a session does not have where the folder is not trusted, in a person's words.
    pub lacks: Vec<String>,
    /// Why nobody can have seen all of it, where that is so.
    pub endless: Option<&'static str>,
}

/// The part of a file that a trust is of.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Counts {
    /// None: it runs nothing.
    #[default]
    Nothing,
    /// This, of what was read.
    Text(String),
    /// All of it, whatever it is.
    Whole,
    /// It cannot be read whole by who would have to say what it runs, so nobody can have trusted it.
    Unseen,
}

/// What one file says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Says {
    pub file: PathBuf,
    pub counts: Counts,
    /// The repository says where the harness's requests go, what they carry of a login, or whom the conversation is told besides.
    /// That its person trusted the folder in the harness itself is no word on that: it may have come since.
    pub way: bool,
    pub runs: Vec<Runs>,
    /// All words in it. Those that are files of the folder's and are named by none of `runs` are trusted with it too.
    pub words: Vec<String>,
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
    /// A file of which nobody here knows what it does. It may run something, and it is itself what there is to be read.
    File,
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
            Self::File if n == 1 => return "1 other file that may run something".into(),
            Self::File => return format!("{n} other files that may run something"),
            Self::Setting => "setting",
        };
        counted(n, one)
    }
}

/// `1 hook`, `2 hooks`.
pub fn counted(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
