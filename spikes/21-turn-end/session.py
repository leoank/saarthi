#!/usr/bin/env python3
"""One claude session of a kind (hand, wrapped, spawned), driven through a script of turns, with every
hook and every transcript line stamped as it arrives. session.py <kind> <script> <root> writes
<root>/<kind>-<script>/log.jsonl: kinds, ids, lengths and times, no text."""
import fcntl, glob, hashlib, http.server, json, os, pty, select, signal, struct, subprocess, sys, termios, threading, time, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
KIND, SCRIPT, ROOT = sys.argv[1], sys.argv[2], os.path.realpath(sys.argv[3])
MODEL = os.environ.get("MODEL", "haiku")
NAME = f"b3-{KIND}-{SCRIPT}-{os.getpid()}"
root = f"{ROOT}/{KIND}-{SCRIPT}"
cfg, cwd, sid = f"{root}/cfg", f"{root}/target/live-work-b3", str(uuid.uuid4())
os.makedirs(cfg), os.makedirs(cwd)
subprocess.run(["git", "init", "-q", cwd], check=True)
log, lock = open(f"{root}/log.jsonl", "w"), threading.Lock()
hooks, lines, results = [], [], []  # what came, in order


def put(ev, **d):
    d = {"t": time.time(), "ev": ev, **d}
    with lock:
        {"hook": hooks, "line": lines, "result": results}.get(ev, []).append(d)
        log.write(json.dumps(d) + "\n"), log.flush()
    return d


def sha(s):
    return hashlib.sha256(s.strip().encode()).hexdigest()[:12] if s.strip() else ""


path = f"{cfg}/projects/{''.join(c if c.isalnum() and c.isascii() else '-' for c in cwd)}/{sid}.jsonl"


class Hook(http.server.BaseHTTPRequestHandler):
    """Takes a hook as the node does: over HTTP, answered at once."""

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        size = os.path.getsize(path) if os.path.exists(path) else 0  # what the file held then
        put("hook", name=body["hook_event_name"], size=size, reply=sha(body.get("last_assistant_message") or ""),
            keys=sorted(body), background=len(body.get("background_tasks") or []), error=str(body.get("error") or "")[:60])
        self.send_response(200), self.send_header("Content-Type", "application/json"), self.send_header("Content-Length", "2")
        self.end_headers(), self.wfile.write(b"{}")

    def log_message(self, *_):
        pass


def describe(d):
    """What a line is, without its text."""
    m, a = d.get("message") or {}, d.get("attachment") or {}
    c = m.get("content")
    text = c if isinstance(c, str) else "\n".join(b.get("text", "") for b in c or [] if b.get("type") == "text")
    return {"type": d.get("type"), "sub": d.get("subtype") or a.get("type") or "", "uuid": d.get("uuid"), "mid": m.get("id"),
            "stop": m.get("stop_reason"), "blocks": ["string"] if isinstance(c, str) else [b.get("type") for b in c or []],
            "marker": text.startswith("[Request interrupted by user"), "text": sha(text), "meta": bool(d.get("isMeta")),
            "side": bool(d.get("isSidechain")), "error": bool(d.get("isApiErrorMessage")), "summary": bool(d.get("isCompactSummary")),
            "tag": text[:40].split(">")[0] + ">" if text.startswith("<") else "", "ms": d.get("durationMs"), "origin": d.get("turnOrigin"),
            "op": d.get("operation")}


def follow():
    """Every line of the session's transcript and its subagents', stamped within 5 ms of its writing."""
    at = {}
    while True:
        sub = path[:-6] + "/subagents"
        for p in [path] + ([f"{sub}/{f}" for f in os.listdir(sub) if f.endswith(".jsonl")] if os.path.isdir(sub) else []):
            try:
                size = os.path.getsize(p)
            except OSError:
                continue
            if size <= at.get(p, 0):
                continue
            with open(p, "rb") as f:
                f.seek(at.get(p, 0))
                new = f.read()
            for raw in new[: new.rfind(b"\n") + 1].splitlines(True):
                at[p] = at.get(p, 0) + len(raw)
                put("line", main=p == path, end=at[p], **describe(json.loads(raw)))
        time.sleep(0.005)


def registry():
    """The status claude keeps of itself, which the node reads too (registry.rs)."""
    was = None
    while True:
        for f in glob.glob(f"{cfg}/sessions/*.json"):
            try:
                now = json.load(open(f)).get("status")
            except (OSError, ValueError):
                continue
            if now != was:
                was = now
                put("status", status=now)
        time.sleep(0.01)


srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hook)
threading.Thread(target=srv.serve_forever, daemon=True).start()
threading.Thread(target=follow, daemon=True).start()
threading.Thread(target=registry, daemon=True).start()
events = "SessionStart UserPromptSubmit PreToolUse PermissionRequest PostToolUse Notification Stop SubagentStop SessionEnd StopFailure".split()
hook = [{"hooks": [{"type": "http", "url": f"http://127.0.0.1:{srv.server_port}/hook", "timeout": 600}]}]
settings = {"hooks": {e: hook for e in events}, "alwaysThinkingEnabled": True, "permissions": {"allow": ["Bash", "Agent", "Task", "Write", "Read"]}}
json.dump({"hasCompletedOnboarding": True, "theme": "dark", "projects": {cwd: {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}}},
          open(f"{cfg}/.claude.json", "w"))
args = ["--session-id", sid, "--model", MODEL]
if KIND == "spawned":  # spawner.rs's arguments
    args = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", *args, "--settings", json.dumps(settings), "--permission-mode", "auto"]
    os.mkfifo(f"{root}/in")
    open(f"{root}/out", "w").close()
else:
    json.dump(settings, open(f"{cfg}/settings.json", "w"))

env = {k: os.environ[k] for k in ("HOME", "USER", "PATH")} | {"TERM": "xterm-256color", "LANG": "C.UTF-8",
      "EXP_CFG": cfg, "EXP_KIND": KIND, "EXP_NAME": NAME, "EXP_ROOT": root}
pid, fd = pty.fork()
if pid == 0:
    os.chdir(cwd)
    os.execvpe("saarthi", ["saarthi", "run", "--command", f"{HERE}/shim.sh", "--", *args], env)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))


def drain():
    with open(f"{root}/screen", "wb") as f:
        while True:
            try:
                f.write(os.read(fd, 65536)), f.flush()
            except OSError:
                return


threading.Thread(target=drain, daemon=True).start()
if KIND == "spawned":
    stdin = open(f"{root}/in", "w")

    def stream():
        with open(f"{root}/out") as f:
            part = ""
            while True:
                part += f.readline()
                if not part.endswith("\n"):
                    time.sleep(0.005)
                    continue
                d, part = json.loads(part), ""
                if d.get("type") == "result":
                    put("result", sub=d.get("subtype"), error=d.get("is_error"), size=os.path.getsize(path) if os.path.exists(path) else 0, reply=sha(d.get("result") or ""))

    threading.Thread(target=stream, daemon=True).start()


def keys(b):
    if KIND == "hand":
        subprocess.run(["tmux", "-L", NAME, "send-keys", *b], check=True)
    else:
        os.write(fd, {"Enter": b"\r", "Escape": b"\x1b", "C-u": b"\x15"}.get(b[0]) or b[1].encode())


def send(text):
    if KIND == "spawned":
        stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": text}}) + "\n"), stdin.flush()
    else:
        keys(["-l", text]), time.sleep(0.4), keys(["Enter"])


def interrupt():
    put("interrupt")
    if KIND == "spawned":
        stdin.write(json.dumps({"type": "control_request", "request_id": NAME + str(time.time()), "request": {"subtype": "interrupt"}}) + "\n"), stdin.flush()
    else:  # run.rs: Escape, and Ctrl-U for the prompt claude puts back
        keys(["Escape"]), time.sleep(0.5), keys(["C-u"])


def until(what, n, secs):
    """Waits for more than n of the events what() lists."""
    end = time.time() + secs
    while len(what()) <= n and time.time() < end:
        time.sleep(0.005)
    return len(what()) > n


stops = lambda: results if KIND == "spawned" else [h for h in hooks if h["name"] in ("Stop", "StopFailure")]
tools = lambda: [h for h in hooks if h["name"] == "PreToolUse"]
said = lambda: [h for h in hooks if h["name"] == "UserPromptSubmit"]
marks = lambda: [l for l in lines if l["marker"]]
compacted = lambda: [l for l in lines if l["main"] and l["tag"] == "<local-command-stdout>"] if KIND != "spawned" else results

OK, STORY = "Reply with just: ok", "Write a 900-word story about a lighthouse. No tools."
THINK = "Think it through step by step before you answer: which is larger, 17*23 or 19*21, and by how much? Answer in one sentence."
SLEEP = "Run `sleep 30` with Bash, in the foreground, then reply with just: done"
SCRIPTS = {
    "pilot": [("one", OK), ("tool", "Run `echo one` with Bash, then reply with one short sentence.")],
    "a": [("one", OK), ("same", OK), ("think", THINK), ("tool", "Run `echo one` with Bash, then reply with one short sentence."),
          ("tools", "Run `echo a` and `echo b` as two Bash calls in one message, then reply with one short sentence."),
          ("cut-tool", SLEEP), ("one", OK), ("cut-text", STORY),
          ("background", "Run `sleep 7; echo LATE` with Bash with run_in_background set to true, then at once reply with just: started. When it has finished, reply with just: seen."),
          ("joined", "Run `sleep 5; echo x` with Bash in the foreground, then reply with one short sentence."),
          ("long", "Write about 250 words about rivers. No tools."), ("one", OK), ("compact", "/compact"), ("one", OK)],
    "b": [("one", OK), ("agent", "Use the Agent tool once: have a subagent run `echo hi` with Bash and report its output. Then reply with one short sentence."),
          ("silent", "Run `true` with Bash and then end your turn without writing any text at all."),
          ("cut-early", STORY), ("one", OK), ("cut-tool", SLEEP), ("think", THINK), ("eager", OK),
          ("files", "Write the word plum to plum.txt, read it back, then reply with one short sentence."),
          ("long", "Write about 250 words about lakes. No tools."), ("eager", OK), ("cut-text", STORY), ("one", OK)],
    "c": [("one", OK), ("cut-now", STORY), ("one", OK), ("cut-now", STORY), ("one", OK)],  # before the API has said anything
    "error": [("one", OK)],
}
if KIND != "spawned":
    time.sleep(7)  # the box is ready; the screen cannot be read for it
for i, (what, text) in enumerate(SCRIPTS[SCRIPT]):
    n, t, m, c, u = len(stops()), len(tools()), len(marks()), len(compacted()), len(said())
    put("say", what=what)
    send(text)
    if what.startswith("cut"):
        if what == "cut-tool":
            until(tools, t, 30), time.sleep(1.5)
        elif what == "cut-now":
            until(said, u, 10), time.sleep(0.1)
        else:
            time.sleep(1.0 if what == "cut-early" else 5)
        interrupt()
        until(marks, m, 6)
    elif what == "compact":
        until(compacted, c, 90)
    else:
        if what == "joined":
            until(tools, t, 30), time.sleep(1), send("Say the word plum as well in your reply.")
        ok = until(stops, n, 90)
        if what == "background" and ok:
            ok = until(stops, n + 1, 30)
        if not ok:
            put("missing", what=what)
    if i + 1 < len(SCRIPTS[SCRIPT]) and SCRIPTS[SCRIPT][i + 1][0] == "eager":
        continue  # the next prompt goes as soon as this turn is reported
    time.sleep(2.5)
put("leave")
if KIND == "spawned":
    stdin.close()
else:
    send("/exit")
end = time.time() + 6
while time.time() < end and os.waitpid(pid, os.WNOHANG)[0] == 0:
    time.sleep(0.1)
else:
    if time.time() >= end:
        put("killed")
        if KIND == "hand":
            subprocess.run(["tmux", "-L", NAME, "kill-server"])
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
time.sleep(0.3)
