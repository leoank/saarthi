//! Writing a conversation where its harness looks for it, the one way there is (ADR-0099): from the
//! session's own file where this machine has it, else from the hub's copy as it was fetched, a line at a
//! time, so that the largest transcript takes the memory of its longest line. What is written is a file
//! beside the one meant, looked over and then put in its place, and nothing there is lost: a file that
//! changed meanwhile is left alone, and one that is added to is kept as it was.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use saarthi_harness::{Place, Records, Restore};
use saarthi_proto::node::v2::Author;
use sha2::{Digest, Sha256};

use crate::fork::{own_dir, project};
use crate::transcript::{is_record, last_kept};

/// A conversation to read: a file of its lines, and who wrote them, each with where in it theirs begin.
pub struct Source {
    pub file: PathBuf,
    pub authors: Vec<(u64, Author)>,
}

/// A transcript as it was when it was read: its length and hash.
#[derive(Debug, PartialEq)]
pub struct Stamp(u64, [u8; 32]);

pub fn stamp(path: &Path) -> io::Result<Stamp> {
    let mut hash = Sha256::new();
    let len = io::copy(&mut crate::containment::open(path)?, &mut hash)?;
    Ok(Stamp(len, hash.finalize().into()))
}

/// A transcript that is here and lacks the end of the conversation.
pub struct Behind {
    pub stamp: Stamp,
    /// Its last line that the hub is sent, empty for none: the conversation goes on after it.
    pub last: String,
}

/// What tells a fork's model where it goes on.
pub struct Notice {
    /// When, in RFC 3339.
    pub at: String,
    pub text: String,
}

/// What is to be written.
pub struct Job<'a> {
    pub path: &'a Path,
    /// The last line of the conversation it is to have, by its id.
    pub until: &'a str,
    /// What is there and is added to; `None` for a new file.
    pub behind: Option<Behind>,
    pub notice: Option<Notice>,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// So many lines, and up to where in the file the hub has all of them.
    Written { lines: usize, held: u64 },
    /// The conversation does not have the last line of what is there: the two went different ways.
    Diverged,
}

/// The lines of a file that begin between `from` and `to`, each with where.
fn lines(file: &Path, from: u64, to: u64) -> io::Result<impl Iterator<Item = io::Result<(u64, String)>>> {
    let mut read = crate::containment::open(file)?;
    read.seek(SeekFrom::Start(from))?;
    let (mut read, mut at, mut line) = (BufReader::new(read), from, Vec::new());
    Ok(std::iter::from_fn(move || {
        line.clear();
        match (at < to).then(|| read.read_until(b'\n', &mut line))? {
            Ok(0) => None,
            Ok(n) => {
                let start = at;
                at += n as u64;
                Some(Ok((start, String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string())))
            }
            Err(e) => Some(Err(e)),
        }
    }))
}

/// Whether the transcript at `path` has the line `id`.
pub fn has(records: &dyn Records, path: &Path, id: &str) -> io::Result<bool> {
    for line in lines(path, 0, u64::MAX)? {
        if is_record(records, &line?.1, id) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Source {
    /// Where each stretch was written, for a conversation that goes to `to`. An author's own directory and
    /// the project whose memory it had are in its lines, which are read for them.
    fn places(&self, records: &dyn Records, to: &Place) -> io::Result<Vec<(u64, Place)>> {
        let ends = self.authors.iter().skip(1).map(|(at, _)| *at).chain([u64::MAX]);
        let place = |((from, a), end): (&(u64, Author), u64)| {
            let theirs = || Ok::<_, io::Error>(lines(&self.file, *from, end)?.map_while(Result::ok).map(|(_, l)| l));
            Ok((*from, place_of(records, a, to, theirs()?, theirs()?)))
        };
        self.authors.iter().zip(ends).map(place).collect()
    }
}

/// A new file for this user alone, as the harness writes its transcripts.
pub(crate) fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

/// Takes out of the transcript at `path` the prompt its session was started with, unless that has `told` in it:
/// the harness goes on with the recorded one and would not say what is added now ([[EXP-20261225-e3a6d1]]). Whether
/// it did. The file as it was is kept beside it.
pub fn tell_anew(records: &dyn Records, path: &Path, told: &str) -> io::Result<bool> {
    let mut last = None;
    for line in lines(path, 0, u64::MAX)? {
        last = records.prompt(&line?.1).or(last);
    }
    if last.is_none_or(|prompt| prompt.contains(told)) {
        return Ok(false);
    }
    let (was, part) = (stamp(path)?, path.with_extension("jsonl.part"));
    let _ = std::fs::remove_file(&part);
    let (mut out, mut without) = (BufWriter::new(create(&part)?), records.unprompted());
    for line in lines(path, 0, u64::MAX)? {
        if let Some(line) = without(&line?.1) {
            writeln!(out, "{line}")?;
        }
    }
    out.into_inner().map_err(|e| e.into_error())?.sync_data()?;
    if stamp(path)? != was {
        std::fs::remove_file(&part)?;
        return Err(io::Error::other("it changed meanwhile"));
    }
    replace(&part, path)?;
    Ok(true)
}

/// Puts `part` in the place of the transcript at `path`, which is kept beside it as it was. At no moment is there none.
fn replace(part: &Path, path: &Path) -> io::Result<()> {
    let before = path.with_extension("jsonl.before");
    let _ = std::fs::remove_file(&before);
    // Where a file cannot have two names it is copied.
    std::fs::hard_link(path, &before).or_else(|_| std::fs::copy(path, &before).map(drop))?;
    std::fs::rename(part, path)
}

/// Where the session `a` ran, its lines given twice to look for what only they say.
pub fn place_of(
    records: &dyn Records,
    a: &Author,
    to: &Place,
    lines: impl Iterator<Item = String>,
    mut again: impl Iterator<Item = String>,
) -> Place {
    let session = a.harness_session.clone();
    // The very place it goes to: its lines are written as they are.
    if a.here && a.config == to.config && a.project == project(records, &to.cwd) {
        return Place { session, ..to.clone() };
    }
    Place {
        machine: if a.here { to.machine.clone() } else { "another".into() },
        session,
        cwd: own_dir(records, lines, &a.project).unwrap_or_else(|| a.cwd.clone()),
        last: a.cwd.clone(),
        checkout: String::new(),
        home: a.home.clone(),
        config: a.config.clone(),
        project: again.find_map(|l| records.project(&l)).unwrap_or_default(),
    }
}

/// Writes the conversation of `source` at `to`, which `job` says where and how far. The error is for a
/// person, and leaves everything as it was.
pub fn write(records: &dyn Records, to: Place, source: &Source, job: Job) -> Result<Outcome, String> {
    let path = job.path;
    let part = path.with_extension("jsonl.part");
    let failed = |e: io::Error| format!("could not write the transcript {}: {e}", path.display());
    // Left by a node that was stopped here.
    let _ = std::fs::remove_file(&part);
    let done = match written(records, to, source, &job, &part) {
        Ok(Ok(Outcome::Written { lines, held })) => put(&part, &job).map(|()| Outcome::Written { lines, held }),
        Ok(other) => other,
        Err(e) => Err(failed(e)),
    };
    let _ = std::fs::remove_file(&part);
    done
}

/// Writes the whole of what is to be at the job's path to `part`.
fn written(
    records: &dyn Records,
    to: Place,
    source: &Source,
    job: &Job,
    part: &Path,
) -> io::Result<Result<Outcome, String>> {
    let mut places = source.places(records, &to)?.into_iter().peekable();
    let mut restore: Box<dyn Restore> = records.restore(to);
    let mut out = BufWriter::new(create(part)?);
    let mut size = 0;
    if job.behind.is_some() {
        let mut had = crate::containment::open(job.path)?;
        size = io::copy(&mut had, &mut out)?;
        // One cut in the middle of a line, as by a full disk, does not take the next with it.
        let mut end = *b"\n";
        if size > 0 {
            had.seek(SeekFrom::End(-1))?;
            had.read_exact(&mut end)?;
        }
        if end != *b"\n" {
            out.write_all(b"\n")?;
            size += 1;
        }
    }
    // Lines before the last one there are gone through all the same, as those after them are chained to them.
    let after = job.behind.as_ref().map(|b| b.last.as_str()).filter(|last| !last.is_empty());
    let (mut adding, mut ended, mut count) = (after.is_none(), false, 0);
    for line in lines(&source.file, 0, u64::MAX)? {
        let (at, raw) = line?;
        while let Some((_, place)) = places.next_if(|(from, _)| *from <= at) {
            restore.from(&place);
        }
        if let Some(line) = restore.line(&raw).filter(|_| adding) {
            out.write_all(line.as_bytes())?;
            out.write_all(b"\n")?;
            size += line.len() as u64 + 1;
            count += 1;
        }
        adding = adding || after.is_some_and(|last| is_record(records, &raw, last));
        ended = is_record(records, &raw, job.until);
        if ended {
            break;
        }
    }
    if !adding {
        return Ok(Ok(Outcome::Diverged));
    }
    if !ended {
        return Ok(Err("the last line of the conversation did not come, so nothing was written".into()));
    }
    let held = size;
    if let Some(n) = &job.notice {
        for line in restore.notice(&mut || uuid::Uuid::new_v4().to_string(), &n.at, &n.text) {
            writeln!(out, "{line}")?;
        }
    }
    out.into_inner().map_err(|e| e.into_error())?.sync_data()?;
    // What the harness would go on from.
    if restore.last() != Some(last_kept(records, part)?.as_str()) {
        return Ok(
            Err("the transcript as written does not end where the conversation does, so it was not kept".into()),
        );
    }
    Ok(Ok(Outcome::Written { lines: count, held }))
}

/// Puts what was written in its place.
fn put(part: &Path, job: &Job) -> Result<(), String> {
    let path = job.path;
    let failed = |e: io::Error| format!("could not write the transcript {}: {e}", path.display());
    match &job.behind {
        None if path.exists() => return Err("a session with that id is already here".into()),
        None => {}
        Some(b) => {
            if stamp(path).map_err(failed)? != b.stamp {
                return Err(format!(
                    "the transcript {} changed while the hub's lines came, so it was left alone",
                    path.display()
                ));
            }
            return replace(part, path).map_err(failed);
        }
    }
    std::fs::rename(part, path).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_harness::claude::Claude;

    fn line(id: &str, parent: &str) -> String {
        format!(r#"{{"type":"user","uuid":"{id}","parentUuid":"{parent}","sessionId":"s","cwd":"/w"}}"#) + "\n"
    }

    fn mode(path: &Path) -> u32 {
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(path).unwrap().permissions()) & 0o777
    }

    struct Fixture {
        dir: tempfile::TempDir,
        path: PathBuf,
        source: Source,
    }

    #[test]
    fn a_prompt_that_lacks_what_is_told_now_is_left_out_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.jsonl");
        let prompt = |id: &str, parent: &str, said: &str| {
            format!(
                r#"{{"type":"attachment","uuid":"{id}","parentUuid":"{parent}","attachment":{{"type":"prompt_snapshot","systemPrompt":["You are an agent.","{said}"]}}}}"#
            ) + "\n"
        };
        let was = line("a", "")
            + &prompt("p", "a", "AskUserQuestion")
            + &line("b", "p")
            + &prompt("q", "b", "AskUserQuestion")
            + &line("c", "q");
        std::fs::write(&path, &was).unwrap();
        assert!(!tell_anew(&Claude, &path, "You are an agent.").unwrap());
        assert!(tell_anew(&Claude, &path, "ask with this").unwrap());
        assert_eq!(std::fs::read_to_string(path.with_extension("jsonl.before")).unwrap(), was);
        assert_eq!(mode(&path), 0o600);
        let now = std::fs::read_to_string(&path).unwrap();
        let chain: Vec<(String, String)> = now
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .map(|v| (v["uuid"].as_str().unwrap().into(), v["parentUuid"].as_str().unwrap_or_default().into()))
            .collect();
        assert_eq!(chain, [("a", ""), ("b", "a"), ("c", "b")].map(|(a, b)| (a.to_string(), b.to_string())));
        // With no prompt recorded the harness makes it anew by itself, and one it made since has it.
        assert!(!tell_anew(&Claude, &path, "ask with this").unwrap());
        std::fs::write(&path, now + &prompt("r", "c", "ask with this")).unwrap();
        assert!(!tell_anew(&Claude, &path, "ask with this").unwrap());
    }

    /// The hub has a, b and c, all written where they go.
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hub");
        std::fs::write(&file, line("a", "") + &line("b", "a") + &line("c", "b")).unwrap();
        let author = Author { here: true, project: "-w".into(), cwd: "/w".into(), ..Default::default() };
        Fixture { path: dir.path().join("s.jsonl"), source: Source { file, authors: vec![(0, author)] }, dir }
    }

    impl Fixture {
        fn write(&self, until: &str, behind: Option<Behind>) -> Result<Outcome, String> {
            let to = Place { machine: "here".into(), session: "s".into(), cwd: "/w".into(), ..Default::default() };
            write(&Claude, to, &self.source, Job { path: &self.path, until, behind, notice: None })
        }

        fn behind(&self) -> Option<Behind> {
            let last = last_kept(&Claude, &self.path).unwrap();
            Some(Behind { stamp: stamp(&self.path).unwrap(), last })
        }

        fn files(&self) -> Vec<String> {
            let all = std::fs::read_dir(self.dir.path()).unwrap();
            let mut names: Vec<_> = all.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }
    }

    #[test]
    fn one_that_is_behind_gains_what_it_lacks_and_is_kept_as_it_was() {
        let f = fixture();
        let had = line("a", "") + "{\"type\":\"last-prompt\"}";
        std::fs::write(&f.path, &had).unwrap();
        assert!(!has(&Claude, &f.path, "c").unwrap() && has(&Claude, &f.path, "a").unwrap());
        let done = f.write("c", f.behind()).unwrap();
        let now = std::fs::read_to_string(&f.path).unwrap();
        assert_eq!(now, had.clone() + "\n" + &line("b", "a") + &line("c", "b"));
        assert_eq!(done, Outcome::Written { lines: 2, held: now.len() as u64 });
        assert_eq!(std::fs::read_to_string(f.path.with_extension("jsonl.before")).unwrap(), had);
        assert_eq!(mode(&f.path), 0o600);
        // One with none of the conversation takes it all.
        std::fs::write(&f.path, "").unwrap();
        assert!(matches!(f.write("b", f.behind()), Ok(Outcome::Written { lines: 2, .. })));
    }

    /// A node that is stopped, or a rename that fails, between keeping the old one and putting the new one.
    #[test]
    fn one_that_is_not_put_in_its_place_leaves_the_old_one_there() {
        let f = fixture();
        std::fs::write(&f.path, line("a", "")).unwrap();
        let job = Job { path: &f.path, until: "c", behind: f.behind(), notice: None };
        assert!(put(&f.dir.path().join("none"), &job).is_err());
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), line("a", ""));
    }

    #[test]
    fn nothing_is_written_over_what_is_not_as_it_was_read() {
        let f = fixture();
        std::fs::write(&f.path, line("a", "") + &line("x", "a")).unwrap();
        assert_eq!(f.write("c", f.behind()), Ok(Outcome::Diverged));

        std::fs::write(&f.path, line("a", "")).unwrap();
        let behind = f.behind();
        std::fs::write(&f.path, line("a", "") + &line("y", "a")).unwrap();
        assert!(f.write("c", behind).unwrap_err().contains("left alone"));
        // Nor a new one over another, nor one that lacks its end.
        assert!(f.write("c", None).unwrap_err().contains("already here"));
        std::fs::remove_file(&f.path).unwrap();
        assert!(f.write("gone", None).unwrap_err().contains("last line"));
        assert_eq!(f.files(), ["hub"]);
    }
}
