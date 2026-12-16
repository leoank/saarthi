"""EXP-20261216-qbhtsh: run a command under a pseudo-terminal, render what it draws with a
terminal emulator (pyte), and drive it with steps, writing the rendered screen at each
{"dump": label}. Steps: {"wait": regex on the screen, "timeout": s}, {"send": text},
{"sleep": s}, {"dump": label}. Usage: drive.py OUT STEPS_JSON -- cmd args..."""
import fcntl, json, os, pty, re, select, struct, sys, termios, time, signal
import pyte

out, steps = sys.argv[1], json.loads(sys.argv[2])
cmd = sys.argv[sys.argv.index("--") + 1:]
COLS, ROWS = 120, 45
pid, fd = pty.fork()
if pid == 0:
    for k in [k for k in os.environ if k.startswith("CLAUDE") or k == "AI_AGENT"]:
        del os.environ[k]
    os.environ["TERM"] = "xterm-256color"
    os.execvp(cmd[0], cmd)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
screen = pyte.Screen(COLS, ROWS)
stream = pyte.ByteStream(screen)
log = open(out, "w")

def pump(t):
    r, _, _ = select.select([fd], [], [], t)
    if fd in r:
        try:
            data = os.read(fd, 65536)
        except OSError:
            return False
        if not data:
            return False
        stream.feed(data)
    return True

def shown():
    return "\n".join(l.rstrip() for l in screen.display).rstrip()

def note(s):
    log.write(f"\n### {time.strftime('%H:%M:%S')} {s}\n"); log.flush(); print(s, flush=True)

for st in steps:
    if "wait" in st:
        pat = re.compile(st["wait"]); t0 = time.time()
        while time.time() - t0 < st.get("timeout", 30):
            if pat.search(shown()):
                note(f"matched {st['wait']!r} after {time.time()-t0:.1f}s"); break
            if not pump(0.3):
                note("child exited"); break
        else:
            note(f"TIMEOUT {st['wait']!r}")
    elif "send" in st:
        os.write(fd, st["send"].encode()); note(f"sent {st['send']!r}")
    elif "sleep" in st:
        t0 = time.time()
        while time.time() - t0 < st["sleep"]:
            if not pump(0.2): break
    elif "dump" in st:
        # a moment to draw: a spinner never lets it go quiet
        t0 = time.time()
        while time.time() - t0 < 1.5 and pump(0.2): pass
        note(f"screen {st['dump']}"); log.write(shown() + "\n"); log.flush()
t0 = time.time()
while time.time() - t0 < 3 and pump(0.2): pass
try: os.kill(pid, signal.SIGTERM)
except ProcessLookupError: pass
note("done")
