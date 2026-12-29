#!/usr/bin/env python3
"""EXP-20261229-26appq: Claude Code at a terminal, typed as `saarthi run` types (the text, a second, Enter). What its hooks, its
registry and its transcript say, and what is on the screen."""
import glob, http.server, json, os, pty, re, sys, termios, threading, time

from headless import CLAUDE, CONFIG, ENV, SID, WORK, begin, confined, log, note, put, short  # its files are the same

hooks, modes = [], []


class Hook(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        b = json.loads(self.rfile.read(int(self.headers["content-length"])))
        modes.append(b.get("permission_mode"))
        hooks.append((b["hook_event_name"], b.get("prompt") or b.get("last_assistant_message") or b.get("trigger") or b.get("source") or b.get("reason") or b.get("message") or ""))
        self.send_response(200)
        self.send_header("content-length", "2")
        self.end_headers()
        self.wfile.write(b"{}")


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hook)
threading.Thread(target=server.serve_forever, daemon=True).start()
url = f"http://127.0.0.1:{server.server_port}/hook"
names = ["SessionStart", "SessionEnd", "UserPromptSubmit", "Stop", "StopFailure", "PreCompact", "PostCompact", "Notification", "PermissionRequest"]
put(f"{CONFIG}/settings.json", json.dumps({"theme": "dark", "hooks": {k: [{"hooks": [{"type": "http", "url": url}]}] for k in names}}))


class Terminal:
    def __init__(self, sid):
        self.sid, self.screen = sid, b""
        self.fd, inner = pty.openpty()
        termios.tcsetwinsize(inner, (45, 130))
        self.p = confined([CLAUDE, "--session-id", sid, "--permission-mode", "auto", "--model", "claude-sonnet-5-6"], {**ENV, "TERM": "xterm-256color"}, stdin=inner, stdout=inner, stderr=inner)
        os.close(inner)
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        while True:
            try:
                got = os.read(self.fd, 65536)
            except OSError:
                return
            if not got:
                return
            self.screen += got

    def submit(self, text):
        os.write(self.fd, text.encode())
        time.sleep(1)
        os.write(self.fd, b"\r")

    def status(self):
        for f in glob.glob(f"{CONFIG}/sessions/*.json"):
            v = json.load(open(f))
            return {k: v.get(k) for k in ("status", "sessionId", "waitingFor", "statusUpdatedAt") if k in v}

    def records(self):
        out = []
        for f in sorted(glob.glob(f"{CONFIG}/projects/*/*.jsonl"), key=os.path.getctime):
            out += [(os.path.basename(f)[:8] + os.path.basename(f)[-10:-6], json.loads(l)) for l in open(f)]
        return out


def words(raw):
    s = re.sub(rb"\x1b\][^\x07\x1b]*(\x07|\x1b\\)", b"", raw)
    s = re.sub(rb"\x1b\[[0-9;?<>]*[ -/]*[@-~]|\x1b[()][A-Z0-9]|\x1b.", b" ", s).decode(errors="replace")
    return re.sub(r"[\s─╭╮╰╯│▔▁]+", " ", s)


def tries(t, text, secs=6, esc=False):
    at, asked, had, n = len(t.screen), len(log()), len(t.records()), len(hooks)
    t.submit(text)
    time.sleep(secs)
    print(f"\n== {text!r}")
    note("hooks", hooks[n:])
    note("the model was asked", [e["said"][-1] for e in log()[asked:] if e.get("said")] or "nothing")
    for f, e in t.records()[had:]:
        if e["type"] in ("user", "assistant", "system"):
            note("record", f, short(e))
    note("registry", t.status())
    note("screen", words(t.screen[at:])[-420:])
    if esc:
        os.write(t.fd, b"\x1b")
        time.sleep(2)
        note("after Escape", t.status())


if __name__ == "__main__":
    t = Terminal(SID % 901)
    time.sleep(6)
    note("at the start", t.status(), hooks, words(t.screen)[-300:])
    os.write(t.fd, b"\r")
    time.sleep(2)
    tries(t, "do: say one")
    tries(t, "/compact")
    tries(t, "do: say two")
    tries(t, "/compact keep the numbers")
    tries(t, "/mine")
    tries(t, "/greet Ada")
    tries(t, "/nosuchthing")
    tries(t, "/etc/hosts is wrong")
    tries(t, "/model", 4)
    tries(t, "do: say into the menu", 4, esc=True)
    tries(t, "/config", 4, esc=True)
    tries(t, "/status", 4, esc=True)
    tries(t, "/context", 5)
    print("\n=== at work")
    t.submit("do: slow 6 a long answer")
    time.sleep(2)
    tries(t, "/compact", 14)
    t.submit("do: slow 6 a long answer")
    time.sleep(2)
    tries(t, "/model", 10, esc=True)
    tries(t, "/clear", 4)
    tries(t, "do: say after it", 5)
