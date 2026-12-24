#!/usr/bin/env python3
"""One claude under `saarthi run`, driven through dialogs, with each change of its registry entry stamped.
session.py <unheld|held|letgo> <root> writes <root>/<kind>/log.jsonl: hooks, keys, statuses and the kinds of lines, no text."""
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
    """The reply to a permission request, after the hold this kind of session has."""
    ask = body["tool_name"] == "AskUserQuestion"
    if KIND == "unheld":
        return {}
    time.sleep(8 if KIND == "held" else 4)
    if KIND == "letgo":
        return {}
    d = {"behavior": plan[0]}
    if ask:
        q = body["tool_input"]["questions"]
        d = {"behavior": "allow", "updatedInput": {**body["tool_input"], "answers": {x["question"]: x["options"][0]["label"] for x in q}}}
    elif plan[0] == "deny":
        d["message"] = "not now"
    return {"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": d}}


class Hook(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        put("hook", name=body["hook_event_name"], tool=body.get("tool_name"), kind=body.get("notification_type"))
        reply = decide(body) if body["hook_event_name"] == "PermissionRequest" else {}
        if body["hook_event_name"] == "PermissionRequest":
            put("reply", what=reply.get("hookSpecificOutput", {}).get("decision", {}).get("behavior", "{}"))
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
# what is asked, and what the person does at the dialog (or the hook decides)
PLAN = {"unheld": [(RUN, "yes"), (ASK, "pick"), (RUN, "escape"), (ASK, "escape"), (RUN, "yes")],
        "held": [(RUN, "allow"), (ASK, "allow"), (RUN, "deny"), (RUN, "allow"), (ASK, "allow")],
        "letgo": [(RUN, "yes"), (ASK, "pick"), (RUN, "escape"), (ASK, "pick")]}[KIND]
time.sleep(7)
for i, (text, does) in enumerate(PLAN):
    plan, n = (does,), len(seen)
    put("say", what=("run " if text is RUN else "ask ") + does)
    os.write(fd, text.format(i + 7).encode()), time.sleep(0.5), os.write(fd, b"\r")
    if not until(n, 60, ev="hook", name="PermissionRequest"):
        put("missing", what="no dialog")
        until(n, 30, ev="hook", name=("Stop", "StopFailure")), time.sleep(3)
        continue
    if KIND != "held":
        until(n, 20, ev="reply"), time.sleep(8 if KIND == "unheld" else 6)
        if does == "escape":
            press("escape", b"\x1b")
        elif does == "pick":
            press("pick", b"1"), time.sleep(0.7), press("enter", b"\r")
        else:
            press("yes", b"\r")
    if does == "escape":
        until(n, 5, ev="line", marker=True)
    else:
        until(n, 60, ev="hook", name=("Stop", "StopFailure"))
    time.sleep(4)
os.write(fd, b"/exit"), time.sleep(0.4), os.write(fd, b"\r")
end = time.time() + 6
while time.time() < end and os.waitpid(pid, os.WNOHANG)[0] == 0:
    time.sleep(0.1)
else:
    if time.time() >= end:
        os.kill(pid, signal.SIGTERM)
