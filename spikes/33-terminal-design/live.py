"""Runs `saarthi tui` in a terminal played by this script, which answers what it is asked as kitty does, late, or not at
all: `python3 -I live.py <saarthi> <config home>` against a hub of your own. Says what of it came out."""

import os
import pty
import re
import select
import signal
import sys
import time
import fcntl
import struct
import termios

BIN, HOME = sys.argv[1:3]


def play(answer, env=(), late=0.0, keys=b"", seconds=3.0):
    pid, fd = pty.fork()
    if pid == 0:
        e = {"PATH": "/usr/bin:/bin", "HOME": HOME, "XDG_CONFIG_HOME": HOME, "XDG_CACHE_HOME": HOME + "/cache",
             "TERM": "xterm-kitty", "COLORTERM": "truecolor", **dict(env)}
        os.execve(BIN, [BIN, "tui"], e)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    out, began, asked, answered, typed, drawn = b"", time.time(), None, False, False, None
    while time.time() - began < seconds:
        if select.select([fd], [], [], 0.05)[0]:
            try:
                out += os.read(fd, 65536)
            except OSError:
                break
        if asked is None and b"\x1b]11;?" in out:
            asked = time.time()
        if asked and not answered and answer and time.time() - asked >= late:
            os.write(fd, answer)
            answered = True
        if drawn is None and b"saarthi" in out:
            drawn = time.time() - began
        if keys and not typed and drawn and time.time() - began > seconds - 1:
            os.write(fd, keys)
            typed = True
    os.kill(pid, signal.SIGKILL)
    os.waitpid(pid, 0)
    os.close(fd)
    return out.decode(errors="replace"), drawn


KITTY = b"\x1b]11;rgb:%s\x1b\\\x1b[1;7R\x1b[?62;c"
DARK, LIGHT = KITTY % b"1010/1010/1818", KITTY % b"ffff/ffff/ffff"
AD = b"\x1b]11;rgb:adad/adad/adad\x1b\\\x1b[1;7R\x1b[?62;c"  # letters that are keys

for name, how in {
    "kitty, dark": dict(answer=DARK),
    "kitty, light": dict(answer=LIGHT),
    "kitty, theme = lac": dict(answer=DARK, env={"SAARTHI_THEME": "lac"}),
    "kitty, the file's lac": dict(answer=DARK, env={"SAARTHI_THEME": ""}),
    "kitty, no hindi": dict(answer=DARK, env={"SAARTHI_HINDI": "false"}),
    "answers nothing": dict(answer=b""),
    "answers after 1.5 s": dict(answer=AD, late=1.5, seconds=4),
    "the same without ESC ]": dict(answer=AD[2:], late=1.5, seconds=4),
    "256 colours": dict(answer=DARK, env={"COLORTERM": "", "TERM": "tmux-256color"}),
    "16 colours": dict(answer=DARK, env={"COLORTERM": "", "TERM": "xterm"}),
    "NO_COLOR": dict(answer=DARK, env={"NO_COLOR": "1"}),
}.items():
    how["env"] = {"SAARTHI_THEME": "terminal", **how.get("env", {})}
    out, drawn = play(keys=b"3", **how)
    grounds = sorted(set(re.findall(r"48;2;\d+;\d+;\d+|48;5;\d+", out)))
    inks = len(set(re.findall(r"38;2;\d+;\d+;\d+|38;5;\d+", out)))
    # The `r` of a colour's `rgb:` would reload, and only that says so.
    ran = "reloading" in out
    print(f"{name:22} first drawn {drawn and round(drawn, 2)} s, hindi {out.count(chr(27) + ']66;') - 1}, inks {inks}, "
          f"grounds {grounds[:3]}, the 3 typed last worked {'No machine' in out}, an answer ran as keys {ran}")
