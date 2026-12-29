//! `saarthi run` starts a second of its program for a moment, asks it for the commands that the first takes, and ends it (ADR-0119).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use saarthi_harness::Beside;
use serde_json::Value;

/// How long it may take, from its start.
const SAYS_IN: Duration = Duration::from_secs(8);
/// How long it has to go by itself.
const GOES_IN: Duration = Duration::from_secs(1);

pub(crate) struct Second {
    pub command: String,
    /// The person's arguments to the first.
    pub first: Vec<String>,
    /// The variables that the first was not given either.
    pub without: Vec<String>,
    /// Where its passing files go, a folder that is there for as long as it runs.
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
        std::fs::create_dir_all(&self.files).map_err(|e| format!("{}: {e}", self.files.display()))?;
        let said = self.run(harness);
        let _ = std::fs::remove_dir_all(&self.files);
        match said {
            Ok(Some(Err(why))) => Err(refused.insert(why).clone()),
            Ok(Some(Ok(body))) => Ok(body),
            Ok(None) => Err(format!("a second {} did not say which commands it takes", self.command)),
            Err(e) => Err(format!("starting a second {}: {e}", self.command)),
        }
    }

    fn run(&self, harness: &dyn Beside) -> std::io::Result<Option<Result<Value, String>>> {
        let read = |path: &str| std::fs::read_to_string(path).ok();
        let invocation = harness.invocation(&self.first, std::process::id(), &self.files, &read);
        let mut command = Command::new(&self.command);
        self.without.iter().for_each(|name| _ = command.env_remove(name));
        command.args(invocation.args).envs(invocation.env);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // SAFETY: setsid is one of the calls that may come between fork and exec. By it the second has nothing of the person's
        // terminal, and all that it starts is one group.
        unsafe { command.pre_exec(|| (libc::setsid() != -1).then_some(()).ok_or_else(std::io::Error::last_os_error)) };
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
        let said = std::iter::from_fn(|| lines.recv_timeout(left()).ok()).find_map(|line| harness.reads(&line));

        let signal = |signal| unsafe { libc::kill(-(child.id() as libc::pid_t), signal) };
        // By this one it takes itself out of the registry; what is left of its group after that is killed.
        signal(libc::SIGTERM);
        let until = Instant::now() + GOES_IN;
        // SAFETY: waitid leaves the child to be waited for, so that its group's number is nobody else's yet.
        let gone = || unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let how = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
            libc::waitid(libc::P_PID, child.id() as libc::id_t, &mut info, how) != 0 || info.si_pid() != 0
        };
        while !gone() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        signal(libc::SIGKILL);
        child.wait()?;
        Ok(said)
    }
}
