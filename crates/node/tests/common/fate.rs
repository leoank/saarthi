//! What became of the sessions of a test that waited in vain for one of them.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

/// What the nodes of this process logged, the last words of their sessions among it.
static LOG: Mutex<Vec<u8>> = Mutex::new(Vec::new());

struct Log;

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        LOG.lock().unwrap().write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Keeps what this process logs from here on, unless a test of it has a log of its own.
pub fn listen() {
    let _ = tracing_subscriber::fmt().with_ansi(false).with_writer(|| Log).try_init();
}

/// Of each session that was started under a folder: whether its process still runs, and the last that was logged of it.
pub fn fate(folder: &Path) -> String {
    let folder = folder.to_string_lossy();
    // The same folder by either of its names on a Mac.
    let folder = folder.trim_start_matches("/private");
    let log = String::from_utf8_lossy(&LOG.lock().unwrap()).into_owned();
    let mut out = String::new();
    for start in log.lines().filter(|l| l.contains("spawned a session") && l.contains(folder)) {
        let of = |name| start.split_once(name).and_then(|(_, rest)| rest.split(' ').next()).unwrap_or_default();
        let (session, pid) = (of("session="), of("pid="));
        let runs = Command::new("/bin/sh").args(["-c", r#"kill -0 "$0" 2> /dev/null"#, pid]).status();
        let runs = if runs.is_ok_and(|s| s.success()) { "still runs" } else { "is gone" };
        out += &format!("\nsession {session}, process {pid}, {runs}; logged of it last:");
        let of_it: Vec<&str> = log.lines().filter(|l| l.contains(session)).collect();
        for line in &of_it[of_it.len().saturating_sub(10)..] {
            out += &format!("\n  {line}");
        }
    }
    if out.is_empty() { format!("\nno session was started under {folder}") } else { out }
}

/// The same for whoever waits for something in the log of a stand-in, with the end of that.
pub fn fate_by(log: &Path) -> String {
    // Beside it, or above it, is where the test's sessions work.
    let folder = log.ancestors().skip(1).find(|a| a.join("work").exists()).unwrap_or(log.parent().unwrap());
    let text = std::fs::read_to_string(log).unwrap_or_else(|e| format!("(no log: {e})"));
    let lines: Vec<&str> = text.lines().collect();
    let last: Vec<String> =
        lines[lines.len().saturating_sub(5)..].iter().map(|l| l.chars().take(400).collect()).collect();
    format!("{}\nit wrote down last:\n  {}", fate(folder), last.join("\n  "))
}
