//! `saarthi run` starts a second of its program for a moment, asks it for the commands that the first takes, and ends it (ADR-0119).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use saarthi_harness::Beside;
use serde_json::Value;

use crate::alone::alone;

/// How long it may take, from its start.
const SAYS_IN: Duration = Duration::from_secs(8);
/// The most of a file of the person's that is read for it.
const FILE_MOST: u64 = 1 << 20;
/// How long it has to go by itself.
const GOES_IN: Duration = Duration::from_secs(1);

/// How the folder of the passing files begins, before the number of the wrapper.
const FOLDER: &str = "beside-";

/// A file that is one, and no pipe that nobody writes to.
fn read(path: &str) -> Option<String> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).ok()?;
    let mut text = String::new();
    let ours = file.metadata().is_ok_and(|m| m.is_file() && m.len() <= FILE_MOST);
    (ours && file.take(FILE_MOST).read_to_string(&mut text).is_ok()).then_some(text)
}

pub(crate) struct Second {
    pub command: String,
    /// The person's arguments to the first.
    pub first: Vec<String>,
    /// The variables that the first was not given either.
    pub without: Vec<String>,
    /// Where the folders are in which such ones have their passing files, each for as long as it runs.
    pub files: PathBuf,
    /// Why it is not asked again. Held while one runs.
    pub refused: Mutex<Option<String>>,
}

impl Second {
    /// What it says of its commands, for the node's harness to read.
    pub fn ask(&self, harness: &dyn Beside) -> Result<Value, String> {
        let mut refused = self.refused.lock().unwrap();
        if let Some(why) = &*refused {
            return Err(why.clone());
        }
        self.sweep();
        let files = self.files.join(format!("{FOLDER}{}", std::process::id()));
        std::fs::create_dir_all(&files).map_err(|e| format!("{}: {e}", files.display()))?;
        let said = self.run(harness, &files);
        let _ = std::fs::remove_dir_all(&files);
        match said {
            Ok(Some(Err(why))) => Err(refused.insert(why).clone()),
            Ok(Some(Ok(body))) => Ok(body),
            Ok(None) => Err(format!("a second {} did not say which commands it takes", self.command)),
            Err(e) => Err(format!("starting a second {}: {e}", self.command)),
        }
    }

    /// Takes away what a `saarthi run` left that was killed.
    fn sweep(&self) {
        for file in std::fs::read_dir(&self.files).into_iter().flatten().flatten() {
            let name = file.file_name();
            let pid = name.to_str().and_then(|n| n.strip_prefix(FOLDER)?.parse::<libc::pid_t>().ok());
            // SAFETY: signal 0 only asks whether the process exists.
            let gone = |pid| unsafe { libc::kill(pid, 0) } != 0
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
            if pid.is_some_and(|pid| pid > 0 && gone(pid)) {
                let _ = std::fs::remove_dir_all(file.path());
            }
        }
    }

    fn run(&self, harness: &dyn Beside, files: &Path) -> std::io::Result<Option<Result<Value, String>>> {
        let invocation = harness.invocation(&self.first, std::process::id(), files, &read);
        let mut command = Command::new(&self.command);
        self.without.iter().for_each(|name| _ = command.env_remove(name));
        command.args(invocation.args).envs(invocation.env);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // SAFETY: both make system calls alone, which may come between fork and exec. By `setsid` it has nothing of the
        // person's terminal, and is a group.
        unsafe {
            command.pre_exec(|| (libc::setsid() != -1).then_some(()).ok_or_else(std::io::Error::last_os_error));
            command.pre_exec(alone);
        }
        let until = Instant::now() + SAYS_IN;
        let mut child = command.spawn()?;
        let (mut stdin, stdout) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"));
        // One that is gone already has said nothing, which the lines tell.
        let _ = stdin.write_all((harness.asks() + "\n").as_bytes());
        let (tell, lines) = mpsc::channel();
        std::thread::spawn(move || {
            BufReader::new(stdout).lines().map_while(Result::ok).try_for_each(|line| tell.send(line))
        });
        let left = || until.saturating_duration_since(Instant::now());
        let said =
            std::iter::from_fn(|| lines.recv_timeout(left()).ok()).find_map(|line| harness.reads(&line, &self.first));

        let signal = |signal| unsafe { libc::kill(-(child.id() as libc::pid_t), signal) };
        // By this one it takes itself out of the registry, and runs the hooks of an end, if it runs any: not where it did.
        let by_itself = !matches!(said, Some(Err(_)));
        if by_itself {
            signal(libc::SIGTERM);
        }
        let until = Instant::now() + GOES_IN;
        // SAFETY: waitid leaves the child to be waited for, so that its group's number is nobody else's yet.
        let gone = || unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let how = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
            libc::waitid(libc::P_PID, child.id() as libc::id_t, &mut info, how) != 0 || info.si_pid() != 0
        };
        while by_itself && !gone() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        signal(libc::SIGKILL);
        child.wait()?;
        Ok(said)
    }
}
