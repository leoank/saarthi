"""What a terminal makes of the design's words and signs: writes each, asks where the cursor is, and prints what came back.
`probe.py` in a terminal asks that one; `probe.py ghostty` asks Ghostty's parser (`$LIBGHOSTTY_VT`), without a window."""

import ctypes
import os
import re
import select
import sys
import time

WORDS = {"needs": ("आज्ञा", 3), "working": ("कार्यरत", 5), "ready": ("परिणाम", 5), "asks": ("प्रश्न", 3), "prompt": ("निर्देश", 5),
         "history": ("इतिहास", 5), "machines": ("यंत्र", 2), "accounts": ("कोष", 2), "usage": ("उपयोग", 4)}
SIGNS = "▸▹⊕⊗×❯›▾▐█▌▏☐☑╭╮╰╯│─┄↻⋯"
CPR = rb"\x1b\[(\d+);(\d+)R"


class Tty:
    name = f"{os.environ.get('TERM')} {os.environ.get('TERM_PROGRAM', '')} COLORTERM={os.environ.get('COLORTERM')}"

    def __init__(s):
        import tty
        s.fd = os.open("/dev/tty", os.O_RDWR)
        tty.setraw(s.fd)

    def ask(s, data, end, wait=0.5):
        os.write(s.fd, data)
        got, until = b"", time.time() + wait
        while time.time() < until and not re.search(end, got):
            if select.select([s.fd], [], [], 0.02)[0]:
                got += os.read(s.fd, 4096)
        return got


class Ghostty:
    name = "libghostty-vt"

    def __init__(s):
        lib = s.lib = ctypes.CDLL(os.environ["LIBGHOSTTY_VT"] + "/lib/libghostty-vt.dylib")
        s.got, s.t = b"", ctypes.c_void_p()
        lib.ghostty_terminal_new(None, ctypes.byref(s.t), ctypes.c_uint16(100), ctypes.c_uint16(24))
        kind = ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_char), ctypes.c_size_t)

        def answer(_t, _u, p, n):
            s.got += ctypes.string_at(p, n)

        s.keep = kind(answer)
        lib.ghostty_terminal_set(s.t, 1, s.keep)

    def ask(s, data, _end, wait=0):
        s.got = b""
        s.lib.ghostty_terminal_vt_write(s.t, data, ctypes.c_size_t(len(data)))
        return s.got


def cells(term, text):
    got = term.ask(b"\r" + text + b"\x1b[6n", CPR)
    at = re.search(CPR, got)
    term.ask(b"\r\x1b[2K", rb"$", 0.01)
    return int(at[2]) - 1 if at else None


def main():
    term = Ghostty() if sys.argv[1:] == ["ghostty"] else Tty()
    out = [f"# {term.name}"]
    for key, (word, w) in WORDS.items():
        big = f"\x1b]66;s=2:w={w}:n=3:d=4;{word}\x07".encode()
        out.append(f"{key:9} printed {cells(term, word.encode())}  by OSC 66 {cells(term, big)} of {2 * w}")
    wide = [(s, cells(term, s.encode())) for s in SIGNS]
    out.append("signs not one cell: " + (", ".join(f"{s} {n}" for s, n in wide if n != 1) or "none"))
    began = time.time()
    ground = term.ask(b"\x1b]11;?\x07\x1b[c", rb"\x1b\[\?[\d;]*c")
    out.append(f"OSC 11 and CSI c: {ground!r} in {1000 * (time.time() - began):.0f} ms")
    out.append(f"after it all, the line holds: {cells(term, b'')}")
    print("\r\n".join(out) + "\r", file=open(os.environ["OUT"], "a") if os.environ.get("OUT") else sys.stdout)


main()
