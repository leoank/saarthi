//! The programs that tests write and start.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes a program that is started next. A child writes it: a file that this process has open for writing is also open in
/// whatever another test's thread forks just then, until that execs, and Linux starts none that is ("Text file busy").
pub fn write_program(file: impl AsRef<Path>, text: impl AsRef<[u8]>) {
    let mut child = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(file.as_ref())
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(text.as_ref()).unwrap();
    assert!(child.wait().unwrap().success(), "{} was not written", file.as_ref().display());
}
