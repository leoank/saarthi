#!/usr/bin/env python3
"""One claude under `saarthi run`, its questions answered by the node's keys (EXP-20261224-t30xka).
session.py answers <root> writes <root>/answers/log.jsonl: hooks, keys, statuses and the kinds of lines, no text."""
import fcntl, glob, http.server, json, os, pty, signal, struct, subprocess, sys, termios, threading, time, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
KIND, root = sys.argv[1], os.path.realpath(sys.argv[2]) + "/" + sys.argv[1]
cfg, cwd, sid = f"{root}/cfg", f"{root}/target/live-work-b2", str(uuid.uuid4())
os.makedirs(cfg), os.makedirs(cwd)
subprocess.run(["git", "init", "-q", cwd], check=True)
log, lock, seen = open(f"{root}/log.jsonl", "w"), threading.Lock(), []


def put(ev, **d):
    d = {"t": time.time(), "ev": ev, **d}
    with lock:
        seen.append(d), log.write(json.dumps(d) + "\n"), log.flush()


def decide(body):
    """The reply to a permission request: at once, or after 8 s when the turn says it is held."""
    if plan[0].startswith("held"):
        time.sleep(8)
    return {}


class Hook(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        put("hook", name=body["hook_event_name"], tool=body.get("tool_name"), kind=body.get("notification_type"), ours=MARK in body.get("prompt", ""))
        reply = decide(body) if body["hook_event_name"] == "PermissionRequest" else {}
        if body["hook_event_name"] == "PermissionRequest":
            put("reply", what="{}")
        self.send_response(200), self.send_header("Content-Type", "application/json")
        out = json.dumps(reply).encode()
        self.send_header("Content-Length", str(len(out))), self.end_headers(), self.wfile.write(out)

    def log_message(self, *_):
        pass


def registry():
    was = None
    while True:
        for f in glob.glob(f"{cfg}/sessions/*.json"):
            try:
                e = json.load(open(f))
            except (OSError, ValueError):
                continue
            now = {k: v for k, v in e.items() if k in ("status", "waitingFor") or "wait" in k.lower()}
            if now != was:
                was = now
                put("status", entry=now)
        time.sleep(0.01)


def follow():
    path, at = f"{cfg}/projects/{''.join(c if c.isalnum() and c.isascii() else '-' for c in cwd)}/{sid}.jsonl", 0
    while True:
        if os.path.exists(path) and os.path.getsize(path) > at:
            with open(path, "rb") as f:
                f.seek(at)
                new = f.read()
            new = new[: new.rfind(b"\n") + 1]
            at += len(new)
            for raw in new.splitlines():
                d = json.loads(raw)
                c = (d.get("message") or {}).get("content")
                text = c if isinstance(c, str) else "".join(b.get("text", "") for b in c or [] if isinstance(b, dict))
                if d.get("uuid") and d["type"] != "attachment":
                    put("line", type=d["type"], sub=d.get("subtype") or "", marker=text.startswith("[Request interrupted by user"))
        time.sleep(0.005)


srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hook)
for f in (srv.serve_forever, registry, follow):
    threading.Thread(target=f, daemon=True).start()
plan = ("",)
MARK = "the word pear"  # what tells the prompt typed at a dialog from the others
events = "UserPromptSubmit PreToolUse PermissionRequest PostToolUse Notification Stop SessionEnd StopFailure".split()
hook = [{"hooks": [{"type": "http", "url": f"http://127.0.0.1:{srv.server_port}/hook", "timeout": 600}]}]
json.dump({"hooks": {e: hook for e in events}}, open(f"{cfg}/settings.json", "w"))
json.dump({"hasCompletedOnboarding": True, "theme": "dark", "projects": {cwd: {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}}},
          open(f"{cfg}/.claude.json", "w"))
env = {k: os.environ[k] for k in ("HOME", "USER", "PATH")} | {"TERM": "xterm-256color", "LANG": "C.UTF-8", "EXP_CFG": cfg}
pid, fd = pty.fork()
if pid == 0:
    os.chdir(cwd)
    os.execvpe("saarthi", ["saarthi", "run", "--command", f"{HERE}/shim.sh", "--", "--session-id", sid, "--model", "haiku", "--permission-mode", "default"], env)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))


def drain():
    with open(f"{root}/screen", "wb") as f:
        while True:
            try:
                f.write(os.read(fd, 65536)), f.flush()
            except OSError:
                return


threading.Thread(target=drain, daemon=True).start()


def press(what, b):
    put("key", what=what), os.write(fd, b)


def until(n, secs, **want):
    """Waits for the first of these among what came after the n-th."""
    end = time.time() + secs
    while time.time() < end:
        for d in seen[n:]:
            if all(d.get(k) == v or isinstance(v, tuple) and d.get(k) in v for k, v in want.items()):
                return True
        time.sleep(0.005)
    return False


RUN = "Run exactly `python3 -c 'print(6*{})'` with Bash, once, then reply with just its output. If it is refused, reply with just: refused"
ASK = "Use the AskUserQuestion tool once to ask me which fruit, with the options apple and pear, then reply with just my pick."
TWO = ("Use the AskUserQuestion tool once, with exactly two questions in the one call: first, which fruit, single choice, with the options apple, banana and "
       "cherry; second, which colours, multiSelect true, with the options red, green and blue. Then reply with just the picks.")
PLAN = {"answers": [(TWO, ["2", "1", "3", "\x1b[C", "\r"]), (TWO, ["4", "mango", "\r", "2", "\x1b[C", "\r"]), (ASK, ["1"])]}[KIND]
time.sleep(7)
for i, (text, keys) in enumerate(PLAN):
    plan, n = ("answer",), len(seen)
    put("say", what="one question" if text is ASK else "two questions, own words" if "mango" in keys else "two questions")
    os.write(fd, text.encode()), time.sleep(0.5), os.write(fd, b"\r")
    if not until(n, 60, ev="hook", name="PermissionRequest"):
        put("missing", what="no dialog")
        until(n, 30, ev="hook", name=("Stop", "StopFailure")), time.sleep(3)
        continue
    time.sleep(3)
    for k in keys:
        press(repr(k), k.encode()), time.sleep(0.4)
    until(n, 60, ev="hook", name=("Stop", "StopFailure"))
    time.sleep(3)
os.write(fd, b"/exit"), time.sleep(0.4), os.write(fd, b"\r")
end = time.time() + 6
while time.time() < end and os.waitpid(pid, os.WNOHANG)[0] == 0:
    time.sleep(0.1)
else:
    if time.time() >= end:
        os.kill(pid, signal.SIGTERM)
