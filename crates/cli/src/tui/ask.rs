//! What the terminal says of itself, asked once before the first drawing (ADR-0106): its ground, and whether it draws
//! a word larger than a line (OSC 66), as then the cursor moves by the cells that were said. `CSI c`, which every
//! terminal answers, comes last and ends it.

use std::io::{IsTerminal, Read, Write};
use std::time::{Duration, Instant};

use super::theme::Rgb;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    pub ground: Option<Rgb>,
    pub hindi: bool,
}

/// How long a terminal has to answer; one far away over ssh takes its time, one that answers nothing is none we know.
const WAIT: Duration = Duration::from_secs(1);

/// Asks; in raw mode, and before anything else reads the keys.
pub fn ask() -> Told {
    if !std::io::stdin().is_terminal() {
        return Told::default();
    }
    let question = b"\x1b]11;?\x1b\\\r\x1b]66;s=2:w=3; \x07\x1b[6n\r\x1b[2K\x1b[c";
    let mut out = std::io::stdout();
    if out.write_all(question).and_then(|()| out.flush()).is_err() {
        return Told::default();
    }
    let (mut got, began) = (Vec::new(), Instant::now());
    while !ended(&got) {
        let left = WAIT.saturating_sub(began.elapsed()).as_millis() as i32;
        let mut fd = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
        // SAFETY: one descriptor, for as long as the call.
        if left == 0 || unsafe { libc::poll(&mut fd, 1, left) } <= 0 {
            break;
        }
        let mut some = [0; 256];
        match std::io::stdin().read(&mut some) {
            Ok(n) if n > 0 => got.extend_from_slice(&some[..n]),
            _ => break,
        }
    }
    read(&got)
}

fn ended(got: &[u8]) -> bool {
    let got = String::from_utf8_lossy(got);
    got.split("\x1b[?").skip(1).any(|s| s.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';').starts_with('c'))
}

fn read(got: &[u8]) -> Told {
    let got = String::from_utf8_lossy(got);
    // `rgb:1212/1010/1010`, two or four digits each.
    let ground = got.split("]11;rgb:").nth(1).and_then(|s| {
        let end = s.find(['\x07', '\x1b']).unwrap_or(s.len());
        let part = |p: &str| u8::from_str_radix(p.get(..2)?, 16).ok();
        let mut parts = s[..end].split('/');
        Some((part(parts.next()?)?, part(parts.next()?)?, part(parts.next()?)?))
    });
    // The column after a word of six cells.
    let hindi = got.split("\x1b[").any(|s| {
        s.split_once(';')
            .is_some_and(|(row, c)| c.starts_with("7R") && !row.is_empty() && row.bytes().all(|b| b.is_ascii_digit()))
    });
    Told { ground, hindi }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_kitty_and_tmux_answer_is_read() {
        let kitty = b"\x1b]11;rgb:1212/1010/1a1a\x1b\\\x1b[4;7R\x1b[?62;c";
        assert!(ended(kitty));
        assert_eq!(read(kitty), Told { ground: Some((0x12, 0x10, 0x1a)), hindi: true });
        let tmux = b"\x1b[1;1R\x1b[?1;2;4c";
        assert!(ended(tmux) && !ended(b"\x1b[1;1R\x1b[?1;2"));
        assert_eq!(read(tmux), Told::default());
        assert_eq!(read(b""), Told::default());
    }
}
