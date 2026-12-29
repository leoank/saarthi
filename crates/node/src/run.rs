//! `saarthi run`: Claude Code under a PTY this process owns, mirrored to the terminal it was
//! started from, so the daemon can interrupt or kill the session and learns when a person
//! types at it (EXP-20261016-rq1403). The wrapper never reads meaning from the terminal output; hooks
//! and the transcript stay the only sources of truth.
//!
//! Plain threads rather than async: every stream here is a blocking file descriptor.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use saarthi_harness::claude::Claude;
use saarthi_harness::{Harness, Intent, Step, Terminal, View};

use crate::beside::Second;
use crate::wrapper::{BEFORE_ENTER, BETWEEN_KEYS, FromWrapper, MOST_TIMES, ToWrapper, TokenReply};

/// Keystroke notices are rate-limited; one per burst of typing is enough.
const KEYSTROKE_EVERY: Duration = Duration::from_millis(250);
/// How long a killed process gets between SIGTERM and SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(5);
/// How often a wrapper without a daemon tries to reach one again, so a session outlives
/// the node's restarts and stays reachable from the app.
const RECONNECT_EVERY: Duration = Duration::from_secs(2);

pub struct Options {
    pub command: String,
    pub args: Vec<String>,
    /// The daemon's wrapper socket.
    pub socket: PathBuf,
    /// Which Claude account the program runs under (ADR-0046).
    pub account: Account,
}

/// The Claude account a wrapped program runs under.
#[derive(Clone, Debug, PartialEq)]
pub enum Account {
    /// The node's default, as the hub holds it; the machine's own login when it has none
    /// or the node cannot be asked.
    NodeDefault,
    /// One of the hub's named tokens; the wrapper refuses to start without it.
    Named(String),
    /// The machine's own login.
    OwnLogin,
}

/// How long the daemon gets to fetch a token from the hub.
const TOKEN_WAIT: Duration = Duration::from_secs(15);

/// One of the hub's accounts, as a wrapped program runs under it.
#[derive(Clone, Debug, PartialEq)]
pub struct HubAccount {
    /// The token's name.
    pub name: String,
    /// The socket to send the program's API requests to (ADR-0051).
    pub api: String,
    /// The account's default model (ADR-0079); empty for Claude Code's own default.
    pub model: String,
}

/// The hub's account for `account`, asked of the daemon, which asks the hub. Ok(None) is the
/// machine's own login. A named token that cannot be had is an error; the default falls
/// back to the own login, saying why when something failed rather than there being no
/// default.
pub fn account_token(socket: &std::path::Path, account: &Account) -> Result<Option<HubAccount>> {
    let name = match account {
        Account::OwnLogin => return Ok(None),
        Account::NodeDefault => None,
        Account::Named(name) => Some(name.clone()),
    };
    let asked = (|| -> Result<TokenReply> {
        let mut s = UnixStream::connect(socket).with_context(|| format!("no node daemon at {}", socket.display()))?;
        s.set_read_timeout(Some(TOKEN_WAIT))?;
        send(&mut s, &FromWrapper::Account { name: name.clone() })?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).context("the node daemon did not answer")?;
        serde_json::from_str(&line).context("the node daemon's answer")
    })();
    let failed = match asked {
        Ok(TokenReply { name, socket: Some(api), error: None, model }) => {
            return Ok(Some(HubAccount { name, api, model }));
        }
        Ok(TokenReply { error: None, .. }) if name.is_none() => return Ok(None),
        Ok(TokenReply { error: Some(e), .. }) => e,
        Ok(_) => "the hub sent no token".to_string(),
        Err(e) => format!("{e:#}"),
    };
    match name {
        Some(name) => anyhow::bail!("no account {name}: {failed}"),
        None => {
            eprintln!(
                "saarthi run: the node's default Claude account could not be had ({failed}); running under this machine's own login"
            );
            Ok(None)
        }
    }
}

type Writer = Arc<Mutex<Box<dyn Write + Send>>>;
/// The link to the daemon while there is one, for keystroke notices.
type Link = Arc<Mutex<Option<UnixStream>>>;

/// Runs the command under a PTY until it exits; returns its exit code.
pub fn run(opts: Options) -> Result<i32> {
    if std::env::var_os("SAARTHI_RUN").is_some() {
        use std::os::unix::process::CommandExt;
        let mut cmd = std::process::Command::new(&opts.command);
        cmd.args(&opts.args);
        let err = cmd.exec();
        anyhow::bail!("executing {}: {err}", opts.command);
    }
    let account = account_token(&opts.socket, &opts.account)?;
    let pty = native_pty_system().openpty(terminal_size()).context("opening a PTY")?;
    let mut cmd = CommandBuilder::new(&opts.command);
    let env = |name: &str| std::env::var(name).ok();
    let launch = account.as_ref().map(|a| Claude.launch(&opts.args, &a.model, &env)).unwrap_or_default();
    let program = std::path::Path::new(&opts.command).file_name().and_then(|n| n.to_str());
    let is_claude = program.is_some_and(|p| Claude.programs().contains(&p));
    if is_claude {
        cmd.args(&launch.args);
    }
    cmd.args(&opts.args);
    cmd.cwd(std::env::current_dir()?);
    // A session started from inside another must not be taken for its child.
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if Claude.marks_child(&name) {
            cmd.env_remove(name.as_ref());
        }
    }
    // A token in the environment wins over the login in the keychain (EXP-20261111-q6sgt8):
    // here a dummy, and the program's API requests go to the daemon's socket and on to the
    // hub, which adds the token (ADR-0051).
    let (token_name, api_socket) = match &account {
        Some(HubAccount { name, api, model }) => {
            for (k, v) in Claude.api_env(std::path::Path::new(api)) {
                cmd.env(k, v);
            }
            for (k, v) in &launch.env {
                cmd.env(k, v);
            }
            match launch.env.is_empty() {
                false => eprintln!("saarthi run: Claude account {name}, model {model}\r"),
                true => eprintln!("saarthi run: Claude account {name}\r"),
            }
            if let (Some(home), Some(edit)) = (std::env::var_os("HOME"), Claude.set_up()) {
                edit_file(&PathBuf::from(home).join(edit.file), edit.edited);
            }
            (name.clone(), api.clone())
        }
        None => {
            for name in Claude.proxied(&env) {
                cmd.env_remove(name);
            }
            (String::new(), String::new())
        }
    };
    let second = is_claude.then(|| {
        let names = std::env::vars_os().filter_map(|(name, _)| name.into_string().ok());
        let without = names.filter(|name| Claude.marks_child(name));
        let others = Claude.proxied(&env).into_iter().chain(crate::own_socket::OTHER_WAYS);
        Arc::new(Second {
            command: opts.command.clone(),
            first: opts.args.clone(),
            without: without.chain(others.chain([crate::own_socket::VARIABLE]).map(String::from)).collect(),
            files: opts.socket.with_file_name(format!("beside-{}", std::process::id())),
            refused: Default::default(),
        })
    });
    cmd.env("SAARTHI_RUN", "1");
    // By which its session calls the hub as itself, once a daemon serves it, and as nobody until then.
    let control = crate::claude_api::host_socket_dir().join(crate::own_socket::name());
    crate::own_socket::OTHER_WAYS.iter().for_each(|way| cmd.env_remove(way));
    cmd.env(crate::own_socket::VARIABLE, &control);
    let mut child = pty.slave.spawn_command(cmd).with_context(|| format!("starting {}", opts.command))?;
    drop(pty.slave);
    let pid = child.process_id().context("the child has no pid")?;
    let writer: Writer = Arc::new(Mutex::new(pty.master.take_writer()?));
    let mut reader = pty.master.try_clone_reader()?;
    let _raw = RawMode::enter();

    // The PTY's output goes to our terminal as it comes, but for the words of its title while the session waits.
    let waits: Arc<Mutex<String>> = Default::default();
    {
        let waits = waits.clone();
        std::thread::spawn(move || {
            let (mut out, mut titles) = (std::io::stdout(), Titles::default());
            let mut buf = [0u8; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                let words = waits.lock().unwrap().clone();
                if n == 0 || out.write_all(&titles.pass(&buf[..n], &words)).and_then(|()| out.flush()).is_err() {
                    break;
                }
            }
        });
    }

    let link: Link = Arc::new(Mutex::new(None));
    {
        let (socket, writer, link) = (opts.socket.clone(), writer.clone(), link.clone());
        let sockets = [api_socket, control.to_string_lossy().into_owned()];
        let token_name = Arc::new(Mutex::new(token_name));
        std::thread::spawn(move || {
            follow_daemon(&socket, pid, &token_name, &sockets, &writer, (&link, second), &waits)
        });
    }

    // Our terminal's input goes to the PTY; a person typing is reported to the daemon.
    {
        let writer = writer.clone();
        std::thread::spawn(move || {
            let mut input = std::io::stdin();
            let mut buf = [0u8; 4096];
            let mut last = Instant::now() - KEYSTROKE_EVERY;
            while let Ok(n) = input.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let typed = &buf[..n];
                if writer.lock().unwrap().write_all(typed).is_err() {
                    break;
                }
                if is_human(typed) && last.elapsed() >= KEYSTROKE_EVERY {
                    last = Instant::now();
                    let mut daemon = link.lock().unwrap();
                    if let Some(stream) = daemon.as_mut()
                        && send(stream, &FromWrapper::Keystroke).is_err()
                    {
                        *daemon = None;
                    }
                }
            }
        });
    }

    // Follow the terminal's size; polling avoids a signal handler for SIGWINCH.
    {
        let master = pty.master;
        std::thread::spawn(move || {
            let mut size = terminal_size();
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let now = terminal_size();
                if (now.rows, now.cols) != (size.rows, size.cols) {
                    size = now;
                    let _ = master.resize(size);
                }
            }
        });
    }

    let status = child.wait()?;
    Ok(status.exit_code() as i32)
}

/// The titles that a program sets for its terminal, as they pass. While the session waits, what it waits for stands
/// before each of them. Claude sets its own anew about every second while it works ([[EXP-20261226-7e2y5h]]), so the words
/// come and go with it, and nothing is written that the program did not write a title for.
#[derive(Default)]
struct Titles {
    /// What came of a sequence that may set a title and is not over.
    part: Vec<u8>,
}

/// A longer one is let go as it is.
const TITLE_MOST: usize = 4096;

impl Titles {
    fn pass(&mut self, came: &[u8], words: &str) -> Vec<u8> {
        if words.is_empty() && self.part.is_empty() {
            return came.to_vec();
        }
        let mut out = Vec::with_capacity(came.len() + words.len());
        for &b in came {
            if self.part.is_empty() && b != 0x1b {
                out.push(b);
                continue;
            }
            self.part.push(b);
            let is_title = match self.part.len() {
                1 => true,
                2 => b == b']',
                3 => b == b'0' || b == b'2',
                4 => b == b';',
                n => n <= TITLE_MOST,
            };
            let ends = if self.part.ends_with(b"\x1b\\") { 2 } else { usize::from(b == 0x07) };
            if !is_title {
                // This may begin another.
                let again = b == 0x1b;
                self.part.truncate(self.part.len() - usize::from(again));
                out.append(&mut self.part);
                self.part.extend(again.then_some(b));
            } else if ends > 0 && self.part.len() > 4 {
                let text = self.part.len() - ends;
                out.extend_from_slice(&self.part[..4]);
                if !words.is_empty() {
                    out.extend_from_slice(words.as_bytes());
                    out.extend_from_slice(" · ".as_bytes());
                }
                out.extend_from_slice(&self.part[4..text]);
                out.extend_from_slice(&self.part[text..]);
                self.part.clear();
            }
        }
        // An escape by itself is most often of something else, and is not to wait for what comes next.
        if self.part.len() < 4 && words.is_empty() {
            out.append(&mut self.part);
        }
        out
    }
}

/// Changes a file, or makes it. A failure is only reported: the program then asks what it asks.
fn edit_file(file: &std::path::Path, edited: fn(&str) -> Option<String>) {
    // A link (one a configuration manager keeps) is not replaced by a file.
    if std::fs::symlink_metadata(file).is_ok_and(|m| m.file_type().is_symlink()) {
        return;
    }
    let now = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return,
    };
    let Some(text) = edited(&now) else { return };
    let write = || -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let tmp = file.with_extension("json.saarthi");
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        std::fs::rename(&tmp, file)
    };
    if let Err(e) = write() {
        eprintln!("saarthi run: could not mark the first-run setup done in {}: {e}\r", file.display());
    }
}

/// Says hello to the daemon and follows its commands for as long as the process runs:
/// when the daemon goes away (a restart, an upgrade) the wrapper says hello again to the
/// next one, which otherwise would take the session for one started by hand. Without a
/// daemon the session runs anyway, unreachable until one appears.
fn follow_daemon(
    socket: &std::path::Path,
    pid: u32,
    // The hub's token it runs under, which a switch changes (ADR-0086).
    account: &Mutex<String>,
    // Its API's, and its session's own.
    [api_socket, control_socket]: &[String; 2],
    writer: &Writer,
    // With what says to it which commands the program takes.
    (link, second): (&Link, Option<Arc<Second>>),
    waits: &Mutex<String>,
) {
    let mut warned = false;
    loop {
        let attempt = UnixStream::connect(socket).and_then(|mut s| {
            send(
                &mut s,
                &FromWrapper::Hello {
                    pid,
                    account: account.lock().unwrap().clone(),
                    api_socket: api_socket.clone(),
                    control_socket: control_socket.clone(),
                    commands: second.is_some(),
                },
            )?;
            Ok((s.try_clone()?, s))
        });
        match attempt {
            Ok((commands, notices)) => {
                *link.lock().unwrap() = Some(notices);
                follow_commands(commands, writer, pid, account, waits, link, &second);
                *link.lock().unwrap() = None;
                // Nobody would say that it is over.
                waits.lock().unwrap().clear();
            }
            Err(e) if !warned => {
                eprintln!(
                    "saarthi run: no node daemon at {} ({e}); this session cannot be reached remotely until one starts\r",
                    socket.display()
                );
                warned = true;
            }
            Err(_) => {}
        }
        std::thread::sleep(RECONNECT_EVERY);
    }
}

fn send(stream: &mut UnixStream, msg: &FromWrapper) -> std::io::Result<()> {
    let mut line = serde_json::to_string(msg)?;
    line.push('\n');
    stream.write_all(line.as_bytes())
}

/// Carries out the daemon's commands until it closes the link.
fn follow_commands(
    stream: UnixStream,
    writer: &Writer,
    pid: u32,
    account: &Mutex<String>,
    waits: &Mutex<String>,
    link: &Link,
    second: &Option<Arc<Second>>,
) {
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        match serde_json::from_str::<ToWrapper>(&line) {
            Ok(ToWrapper::Interrupt { then_prompt }) => {
                let intent = Intent::Interrupt { then: then_prompt.as_deref() };
                let keys = Claude.keys(intent, &View::default());
                keys.into_iter().flat_map(|k| k.steps).for_each(|step| type_step(step, writer));
            }
            Ok(ToWrapper::Prompt { text }) => type_step(Step::Submit(text), writer),
            Ok(ToWrapper::Keys { keys, times }) => type_step(Step::Press { keys, times }, writer),
            Ok(ToWrapper::Account { name }) => *account.lock().unwrap() = name,
            Ok(ToWrapper::Waits { words }) => *waits.lock().unwrap() = words,
            Ok(ToWrapper::Commands) => {
                let (Some(second), Some(harness)) = (second.clone(), Claude.beside()) else { continue };
                let link = link.clone();
                // What is typed meanwhile does not wait for it.
                std::thread::spawn(move || {
                    let (said, error) = match second.ask(harness) {
                        Ok(said) => (said, String::new()),
                        Err(e) => (Default::default(), e),
                    };
                    if let Some(daemon) = link.lock().unwrap().as_mut() {
                        let _ = send(daemon, &FromWrapper::Commands { said, error });
                    }
                });
            }
            Ok(ToWrapper::Kill) => {
                let pid = pid as libc::pid_t;
                unsafe { libc::kill(pid, libc::SIGTERM) };
                std::thread::spawn(move || {
                    std::thread::sleep(KILL_GRACE);
                    if unsafe { libc::kill(pid, 0) } == 0 {
                        unsafe { libc::kill(pid, libc::SIGKILL) };
                    }
                });
            }
            Err(_) => {}
        }
    }
}

/// Types one step, the person's own typing kept out of a prompt until its Enter.
fn type_step(step: Step, writer: &Writer) {
    let put = |w: &mut Box<dyn Write + Send>, bytes: &[u8]| {
        let _ = w.write_all(bytes).and_then(|()| w.flush());
    };
    match step {
        Step::Submit(text) => {
            let mut w = writer.lock().unwrap();
            put(&mut w, text.as_bytes());
            std::thread::sleep(BEFORE_ENTER);
            put(&mut w, b"\r");
        }
        Step::Press { keys, times } => {
            for _ in 0..times.min(MOST_TIMES) {
                put(&mut writer.lock().unwrap(), keys.as_bytes());
                std::thread::sleep(BETWEEN_KEYS);
            }
        }
        Step::Pause(d) => std::thread::sleep(d),
    }
}

/// Whether terminal input holds anything a person typed. Terminals answer a program's
/// queries (cursor position, device attributes, version, mode reports) and announce focus
/// changes on the same input stream; those must not count as a keystroke, or every held
/// request would be released as soon as Claude Code redraws.
pub fn is_human(input: &[u8]) -> bool {
    let mut i = 0;
    while i < input.len() {
        if input[i] != 0x1b {
            return true;
        }
        let Some(&kind) = input.get(i + 1) else {
            return true; // the Escape key
        };
        match kind {
            b'[' => {
                let start = i + 2;
                let mut j = start;
                while j < input.len() && (0x20..=0x3f).contains(&input[j]) {
                    j += 1;
                }
                let Some(&last) = input.get(j) else {
                    return true;
                };
                let params = &input[start..j];
                let report = matches!(params.first(), Some(b'?' | b'>' | b'='))
                    || matches!(last, b'R' | b'n' | b't' | b'c')
                    || (matches!(last, b'I' | b'O') && params.is_empty());
                if !report {
                    return true; // arrows, function keys, pastes, mouse
                }
                i = j + 1;
            }
            // OSC, DCS, APC and PM strings run to BEL or ESC \ and are always replies.
            b']' | b'P' | b'_' | b'^' => {
                let mut j = i + 2;
                while j < input.len() && input[j] != 0x07 && !(input[j] == 0x1b && input.get(j + 1) == Some(&b'\\')) {
                    j += 1;
                }
                i = if input.get(j) == Some(&0x07) { j + 1 } else { j + 2 };
            }
            _ => return true, // Alt with a key
        }
    }
    false
}

fn terminal_size() -> PtySize {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) } == 0;
    if ok && ws.ws_row > 0 && ws.ws_col > 0 {
        PtySize { rows: ws.ws_row, cols: ws.ws_col, pixel_width: ws.ws_xpixel, pixel_height: ws.ws_ypixel }
    } else {
        PtySize::default()
    }
}

/// The terminal in raw mode while the wrapper runs, restored on drop. Nothing to do when
/// stdin is not a terminal.
struct RawMode(Option<libc::termios>);

impl RawMode {
    fn enter() -> Self {
        let mut saved: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &mut saved) } != 0 {
            return Self(None);
        }
        let mut raw = saved;
        unsafe {
            libc::cfmakeraw(&mut raw);
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw);
        }
        Self(Some(saved))
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        if let Some(saved) = &self.0 {
            unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, saved) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TITLE_MOST, Titles};
    use super::{edit_file, is_human};

    #[test]
    fn a_title_says_what_the_session_waits_for_and_nothing_else_is_changed() {
        let came = "\x1b[2J\x1b]0;◐ Claude Code\x07text\x1b]2;two\x1b\\\x1b]8;;http://x\x07link\x1b]8;;\x07\x1b\x1b]0;x\x07\x1b[0m";
        let waits = "\x1b[2J\x1b]0;waits · ◐ Claude Code\x07text\x1b]2;waits · two\x1b\\\x1b]8;;http://x\x07link\x1b]8;;\x07\x1b\x1b]0;waits · x\x07\x1b[0m";
        for size in 1..=came.len() {
            let mut titles = Titles::default();
            let mut all = |words| {
                let pieces = came.as_bytes().chunks(size).flat_map(|c| titles.pass(c, words));
                String::from_utf8(pieces.collect()).unwrap()
            };
            assert_eq!(
                (all(""), all("waits"), all("")),
                (came.into(), waits.into(), came.into()),
                "in pieces of {size}"
            );
        }
        // One that never ends is no title, and is not kept for ever.
        let long = [b"\x1b]0;".as_slice(), &[b'x'; 2 * TITLE_MOST], b"\x1b[m"].concat();
        assert_eq!(Titles::default().pass(&long, "waits"), long);
    }

    #[test]
    fn a_file_is_edited_or_made_and_a_link_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = (dir.path().join("a.json"), dir.path().join("b.json"));
        let read = || std::fs::read_to_string(&file).unwrap();
        edit_file(&file, |now| Some(format!("{now}x")));
        edit_file(&file, |now| Some(format!("{now}y")));
        edit_file(&file, |_| None);
        std::os::unix::fs::symlink(&file, &link).unwrap();
        edit_file(&link, |_| Some("z".into()));
        assert_eq!(read(), "xy");
    }

    #[test]
    fn typing_counts_and_terminal_replies_do_not() {
        for typed in [
            &b"y"[..],
            b"\r",
            b"\x1b",                 // Escape
            b"\x1b[A",               // arrow up
            b"\x1b[15~",             // F5
            b"\x1b[200~hi\x1b[201~", // a paste
            b"\x1b[<0;10;5M",        // a mouse click
            b"\x1bb",                // Alt-b
            b"\x1b[I\x1b[A",         // focus, then an arrow
            b"\x1b[97;5u",           // a key in the kitty keyboard protocol
        ] {
            assert!(is_human(typed), "{typed:?}");
        }
        for reply in [
            &b"\x1b[12;40R"[..],               // cursor position
            b"\x1b[?62;22c",                   // device attributes
            b"\x1b[>1;10;0c",                  // secondary device attributes
            b"\x1b[0n",                        // status
            b"\x1b[I",                         // focus in
            b"\x1b[O",                         // focus out
            b"\x1b[?1u",                       // kitty keyboard flags
            b"\x1b[?2026;2$y",                 // mode report
            b"\x1bP>|iTerm2 3.6\x1b\\",        // terminal version
            b"\x1b]11;rgb:1e1e/1e1e/1e1e\x07", // background colour
            b"\x1b[?62;22c\x1b[12;40R\x1b[I",  // several at once
        ] {
            assert!(!is_human(reply), "{reply:?}");
        }
    }
}
