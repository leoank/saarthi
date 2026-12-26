#!/usr/bin/env python3
"""rehearse.py <0.30.1: saarthi, saarthi-node> <0.31: the same> <0.30.1's hub> <0.31's hub> <grpcurl> <0.30.0: saarthi> [hub|nodes]

The change from 0.30.1 to 0.31 with everything running, in the order `hub` (the hub, the machines one by one, the command line) or
`nodes` (a machine before the hub), and back at each step. After each step the same checks. Loopback and a folder of its own.
KEEP=1 leaves the folder and says where; UNTIL=<step> stops there and leaves all of it running; UNTIL=record leaves the
hub's files alone, in RECORD."""
import fcntl, hashlib, http.server, json, os, pty, re, shutil, signal, socket, socketserver, sqlite3, struct, subprocess, sys, tempfile, termios, threading, time

OLD, NEW, HUB30, HUB31, GRPC, V300 = sys.argv[1:7]
ORDER = (sys.argv[7:] or ["hub"])[0]
HERE = os.path.dirname(os.path.abspath(__file__))
PROTO = os.path.join(HERE, "../../crates/proto/proto")
D = tempfile.mkdtemp(prefix="rh", dir="/private/tmp" if sys.platform == "darwin" else "/tmp")
CURL_DIR = "/usr/bin"
print(D, flush=True)
bad, STEP = [], ""


def port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0)); return s.getsockname()[1]


def step(name):
    global STEP
    STEP = name; print(f"\n== {name}", flush=True)


def ok(what, is_, more=""):
    print(f"  {'ok ' if is_ else 'BAD'} {what}{'' if is_ else ': ' + str(more)[:400]}", flush=True)
    if not is_:
        bad.append(f"{STEP}: {what}: {str(more)[:300]}")
    return is_


def until(f, seconds=30):
    end = time.time() + seconds
    while time.time() < end:
        got = f()
        if got:
            return got
        time.sleep(.15)
    return f()


# ---- what stands in for the Claude API: whose token each request had
asked = []


class Api(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def answer(self, body, kind):
        self.send_response(200); self.send_header("content-type", kind); self.send_header("content-length", str(len(body)))
        self.send_header("anthropic-ratelimit-unified-7d-utilization", "0.2"); self.send_header("anthropic-ratelimit-unified-7d-reset", str(int(time.time()) + 86400))
        self.end_headers(); self.wfile.write(body)

    def do_GET(self):
        self.answer(b'{"data":[]}', "application/json")

    def do_POST(self):
        self.rfile.read(int(self.headers.get("content-length", 0)))
        asked.append(self.headers.get("authorization", ""))
        self.answer(b'event: x\ndata: {"type":"message_start","message":{"model":"claude-opus-5-6","usage":{"input_tokens":3,"output_tokens":0}}}\n\nevent: x\ndata: {"type":"message_delta","usage":{"output_tokens":5}}\n\n', "text/event-stream")


api = socketserver.ThreadingTCPServer(("127.0.0.1", 0), Api); api.daemon_threads = True
threading.Thread(target=api.serve_forever, daemon=True).start()

# ---- the hub
AT, PAGE = f"127.0.0.1:{port()}", port()
write = lambda p, t: (os.makedirs(os.path.dirname(f"{D}/{p}") or D, exist_ok=True), open(f"{D}/{p}", "w").write(t))
write("hub/nodes", "box t-box\nlap t-lap\n"); write("hub/clients", "phone t-phone\nctl t-ctl\n"); write("hub/accounts", "work sk-work\n")
DB = f"{D}/hub/hub.db"
procs = {}
clean = lambda home: {"HOME": home, "USER": "ank", "LOGNAME": "ank", "SHELL": "/bin/bash", "TERM": "xterm-256color", "LANG": "en_US.UTF-8", "XDG_RUNTIME_DIR": f"{home}/run",
                      "PATH": f"{home}/bin:" + os.environ["PATH"]}


def run(name, cmd, env, **kw):
    log = open(f"{D}/{name}.log", "ab")
    log.write(f"--- {cmd[0]}\n".encode()); log.flush()
    procs[name] = subprocess.Popen(cmd, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True, **kw)
    return procs[name]


def end(name, how=signal.SIGTERM):
    p = procs.pop(name); p.send_signal(how)
    try:
        p.wait(40)
    except subprocess.TimeoutExpired:
        ok(f"{name} ends when it is told to", False); p.kill(); p.wait()


hub_is = None


def hub(which):
    """Starts it, and says how long it took to answer."""
    global hub_is
    hub_is = which
    since = time.time()
    run("hub-log", [HUB30 if which == 30 else HUB31, "rehearse", "--ignored", "--nocapture"], {
        "PATH": os.environ["PATH"], "HOME": f"{D}/hub", "RUST_LOG": "info", "DB": DB, "NODES": f"{D}/hub/nodes", "CLIENTS": f"{D}/hub/clients", "ACCOUNTS": f"{D}/hub/accounts",
        "UPSTREAM": f"http://127.0.0.1:{api.server_address[1]}", "LISTEN": AT, "PAGE": f"127.0.0.1:{PAGE}", "ORIGIN": f"http://localhost:{PAGE}"})
    up = until(lambda: procs["hub-log"].poll() is not None or grpc("Hub/Hello", {}, quiet=True), 60)
    if procs["hub-log"].poll() is not None or not up:
        ok(f"a hub of 0.{which} starts", False, open(f"{D}/hub-log.log").read()[-600:]); sys.exit(1)
    return time.time() - since


def back():
    """The guide's way back, with the hub stopped."""
    db = sqlite3.connect(DB); db.execute("DELETE FROM _sqlx_migrations WHERE version > 1"); db.commit(); db.close()


def there_again():
    db = sqlite3.connect(DB)
    for t in ["quotas", "spent", "spenders", "refused"]:
        db.execute(f"DROP TABLE {t}")
    db.commit(); db.close()


def grpc(call, ask, token="t-ctl", quiet=False, version="v2"):
    files = ["accounts", "admin", "hub", "nodes", "requests", "sessions", "stats", "watch"] if version == "v2" else ["control"]
    cmd = [GRPC, "-plaintext", "-max-time", "30", "-import-path", PROTO] + [x for f in files for x in ("-proto", f"saarthi/control/{version}/{f}.proto")]
    cmd += ["-H", f"authorization: Bearer {token}", "-d", json.dumps(ask), AT, f"saarthi.control.{version}.{call}"]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode:
        if not quiet:
            print("    " + " ".join(r.stderr.split())[:300])
        return None
    return json.loads(r.stdout or "{}") or {"done": True}


# ---- the machines
class Machine:
    def __init__(self, name, token):
        self.name, self.home, self.is_ = name, f"{D}/{name}", None
        self.port = port()
        for d in ["bin", "work/app", ".claude/projects", ".claude/sessions", "state", "run", ".config/saarthi"]:
            os.makedirs(f"{self.home}/{d}", exist_ok=True)
        shutil.copy(f"{HERE}/claude", f"{self.home}/bin/claude")
        # A login shell finds the stand-in first, whatever the machine has.
        write(f"{name}/.profile", f'export PATH="{self.home}/bin:$PATH"\n')
        write(f"{name}/token", token); write(f"{name}/.claude/settings.json", json.dumps({"hooks": f"http://127.0.0.1:{self.port}/hook"}))
        write(f"{name}/.claude/CLAUDE.md", "be kind"); write(f"{name}/sandbox-token", "sk-of-the-sandbox")
        write(f"{name}/client-token", "t-ctl")
        write(f"{name}/.config/saarthi/ctl.toml", f'hub = "http://{AT}"\ndirect = true\ntoken_file = "{self.home}/client-token"\n')
        path = json.dumps([f"{self.home}/bin"] + os.environ["PATH"].split(":"))
        # As the owner's: seatbelt, the network open, a token of its own, the holder's socket denied by hand.
        write(f"{name}/profiles.toml", f'''[profiles.sandbox]
backend = "{'seatbelt' if sys.platform == 'darwin' else 'bubblewrap'}"
description = "Confined"
state_dir = "~/state/sandbox"
token_file = "{self.home}/sandbox-token"
path = {path}
readonly = ["~/bin"]
denied = ["~/shells.sock"]
claude_files = ["CLAUDE.md"]
[profiles.sandbox.env]
GIT_CONFIG_GLOBAL = "~/.gitconfig"
NO_API = "1"
''')

    def start(self, which):
        self.is_ = which
        cmd = [f"{OLD if which == 30 else NEW}/saarthi-node", "serve", "--hook-addr", f"127.0.0.1:{self.port}", "--hub", f"http://{AT}", "--token-file", f"{self.home}/token", "--name", self.name,
               "--state-dir", f"{self.home}/state", "--spawn-root", f"{self.home}/work", "--profiles", f"{self.home}/profiles.toml", "--terminal", "--shells-socket", f"{self.home}/shells.sock", "--wrapper-socket", f"{self.home}/w.sock",
               "--registry-secs", "1", "--transcript-poll-ms", "100", "--health-secs", "5", "--claude", "claude"]
        run(self.name, cmd + ([] if which == 30 else ["--pi", "no pi here"]), {**clean(self.home), "RUST_LOG": "info", "OF_THE_SERVICE": "yes"})

    def stop(self):
        end(self.name)

    def file(self, harness):
        import glob
        got = glob.glob(f"{self.home}/.claude/projects/*/{harness}.jsonl") + glob.glob(f"{self.home}/state/sandbox/s/*/claude/projects/*/{harness}.jsonl")
        return got[0] if got else None


box, lap = Machine("box", "t-box"), Machine("lap", "t-lap")


class Terminal:
    """`saarthi run` in a terminal of its own, or `saarthi connect`."""

    def __init__(self, m, args, which=30, bin=None):
        self.pid, self.fd = pty.fork()
        if not self.pid:
            os.chdir(f"{m.home}/work/app"); b = f"{bin or (OLD if which == 30 else NEW)}/saarthi"
            os.execve(b, [b, *args], clean(m.home))
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
        self.said = b""; threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        try:
            while got := os.read(self.fd, 4096):
                self.said += got
        except OSError:
            pass

    def type(self, text):
        try:
            os.write(self.fd, text.encode())
        except OSError:
            ok("the terminal is there", False, self.said[-300:])

    def close(self):
        try:
            os.kill(self.pid, signal.SIGHUP); time.sleep(.5); os.kill(self.pid, signal.SIGKILL)
        except OSError:
            pass


def at(sid):
    """A session as `ctl` names one: its machine, and it."""
    return [sessions()[sid]["node"], sid]


def cli(*args, which=300, m=lap, input=None):
    """The command line of 0.30.0, 0.30.1 or 0.31, as the owner's."""
    b = {300: V300, 30: OLD, 31: NEW}[which]
    r = subprocess.run([f"{b}/saarthi", *args], env=clean(m.home), capture_output=True, text=True, input=input, timeout=90, cwd=m.home)
    return r.returncode, (r.stdout + r.stderr).strip()


# ---- what the hub has
def rows(sql, *a):
    db = sqlite3.connect(f"file:{DB}?mode=ro", uri=True, timeout=20)
    try:
        return db.execute(sql, a).fetchall()
    finally:
        db.close()


def sessions():
    got = grpc("Sessions/List", {"filter": {"life": "LIFE_BOTH"}, "limit": 200}) or {}
    return {f["session"]["id"]: f["session"] for f in got.get("found", [])}


def whole(settle=25):
    """Each session's lines as its transcript has them, once and in their order; whose transcript is gone is passed over."""
    def wrong():
        out = {}
        for sid, h, node in rows("SELECT s.id, s.harness_session, n.name FROM sessions s JOIN nodes n ON n.id = s.node_id"):
            f = {"box": box, "lap": lap}[node].file(h)
            if not f:
                continue
            own = [json.loads(l) for l in open(f)]
            want = [l["uuid"] for l in own if l.get("sessionId") == h and l.get("uuid")]
            got = [r[0] for r in rows("SELECT r.name FROM records r JOIN sessions s ON s.n = r.id >> 32 WHERE r.kind = 1 AND s.id = ? ORDER BY r.id", sid)]
            got = [g for g in got if g in set(want)]
            # A fork has its own alone: what came before is read from the one that it was made of.
            forked = rows("SELECT parent_id FROM sessions WHERE id = ?", sid)[0][0]
            if got != (want[-len(got):] if forked and got else want):
                out[sid] = f"{len(got)} of {len(want)}, {len(got) - len(set(got))} twice"
        return out
    until(lambda: not wrong(), settle)
    return wrong()


KEPT = {"people": "name, role", "tokens": "id, kind, name, person, hash, bootstrap", "accounts": "name, person", "policies": "id, text", "label_rules": "*", "launches": "*", "deleted_sessions": "*",
        "sent_prompts": "*", "given": "*"}


def record():
    """What no change may touch: every row of what was written, and a hash of every line."""
    has = {r[0] for r in rows("SELECT name FROM sqlite_master WHERE type = 'table'")}
    out = {t: {repr(r) for r in rows(f"SELECT {c} FROM {t}")} for t, c in KEPT.items() if t in has}
    out["records"] = {f"{i} {k} {n} {hashlib.sha256(b).hexdigest()}" for i, k, n, b in rows("SELECT id, kind, name, body FROM records")}
    out["events"] = {repr(r) for r in rows("SELECT * FROM events")}
    out["usage"] = {repr(r) for r in rows("SELECT session_id, message_id, output, copy FROM usage_messages")}
    return out


def kept(before, what):
    now = record()
    lost = {t: len(r - now[t]) for t, r in before.items() if r - now[t]}
    one = {t: sorted(r - now[t])[0][:200] for t, r in before.items() if r - now[t]}
    ok(f"what was on the record is there as it was ({what})", not lost, f"{lost} {one}")


def told(sid, text, which=300):
    """Prompts a session by the command line and waits for its reply."""
    code, said = cli("ctl", "prompt", *at(sid), text, which=which)
    if code:
        return f"prompt: {said}"
    got = until(lambda: (sessions().get(sid) or {}).get("lastReply", "").startswith(("did: " + text, "API Error")), 40)
    s = sessions().get(sid) or {}
    return True if s.get("lastReply", "").startswith("did: " + text) else f"{s.get('state')} {s.get('lastReply')!r} {s.get('lastTurn')}"


def pending(sid):
    got = until(lambda: [r for r in (grpc("Requests/List", {}) or {}).get("requests", []) if r["session"] == sid], 15)
    return got[0]["id"] if got else None


def asks(sid, text, which=300):
    code, said = cli("ctl", "prompt", *at(sid), text, which=which)
    return pending(sid) or f"no request: {said}"


def allow(rid, sid, text):
    """By the phone's own call, control v1."""
    node = sessions()[sid]["node"]
    r = grpc("ControlService/Resolve", {"node_id": node, "resolution": {"pending_id": rid, "allow": {}}}, token="t-phone", version="v1", quiet=True) \
        or grpc("Requests/Resolve", {"request": rid, "allow": {}}, token="t-phone")
    s = until(lambda: "(allow" in (sessions().get(sid) or {}).get("lastReply", "") and text in sessions()[sid]["lastReply"], 30)
    return bool(s) or (r, sessions().get(sid, {}).get("lastReply"))


def spawn(node, prompt, account="", profile="", which=300):
    args = ["ctl", "spawn", node, f"{D}/{node}/work/app", prompt]
    args += ["--account", account] if account else ["--own-login"]
    args += ["--profile", profile] if profile else []
    code, said = cli(*args, which=which)
    sid = re.search(r"s_[0-9a-f]+", said)
    if code or not sid:
        return None, said
    sid = sid[0]
    until(lambda: (sessions().get(sid) or {}).get("lastReply"), 40)
    return sid, (sessions().get(sid) or {}).get("lastReply")


live = {}  # what runs, by what it is for


def checks(what):
    """The same after every step."""
    names = {n["name"]: n for n in (grpc("Nodes/List", {}) or {}).get("nodes", [])}
    ok("both machines are linked", until(lambda: sum(1 for n in (grpc("Nodes/List", {}) or {}).get("nodes", []) if n.get("connected")) == 2, 30), names)
    n = str(int(time.time()) % 100000)
    for name, sid in live.items():
        got = told(sid, f"{name} {n}")
        ok(f"{name} goes on", got is True, got)
    for name in ("own", "work", "terminal"):
        if name in live:
            rid = asks(live[name], f"ask {n}")
            ok(f"{name}: a request is held, and allowed from the phone", isinstance(rid, str) and not rid.startswith("no ") and allow(rid, live[name], n) is True, rid)
    for node, account, profile in [("box", "work", ""), ("lap", "", "sandbox"), ("lap", "team", "")]:
        sid, said = spawn(node, f"new {n}", account, profile)
        if ok(f"a new session on {node}, {account or 'its own login'}{', in the sandbox' if profile else ''}", said == f"did: new {n}", said):
            ok("  and it ends", cli("ctl", "kill", *at(sid))[0] == 0)
    code, said = cli("ctl", "fork", *at(live["work"]), "box", f"{D}/box/work/app", f"fork {n}", "--account", "work")
    ok("a fork", code == 0, said)
    for which in (300, 30) + ((31,) if hub_is == 31 else ()):
        for args in (["ctl", "nodes"], ["ctl", "sessions", "--all"], ["ctl", "history"], ["ctl", "stats"], ["ctl", "accounts"], ["ctl", "policies"], ["ctl", "label-rules"], ["ctl", "pending"]):
            code, said = cli(*args, which=which)
            if code:
                ok(f"{' '.join(args)} by 0.{which}", False, said)
    ok("the command lines of 0.30.0 and 0.30.1 answer", True)
    wrong = whole()
    ok("every session's lines are at the hub, once and in order", not wrong, wrong)
    sockets = [json.loads(l) for m in (box, lap) for l in open(f"{m.home}/.claude/started")]
    return sockets


def seed():
    step("a record of 0.30.1's")
    hub(30); end("hub-log")
    # A token of the page's, as the page writes it.
    db = sqlite3.connect(DB)
    db.execute("INSERT INTO tokens (id, kind, name, person, hash, bootstrap, created_ms, created_by) VALUES ('t1', 'client', 'pad', 'owner', ?, 0, 1, 'Saarthi::Person::\"owner\"')", (hashlib.sha256(b"sc_pad").hexdigest(),))
    db.commit(); db.close()
    hub(30)
    ok("a token of the page's lets in", grpc("Hub/Hello", {}, token="sc_pad"))
    grpc("Admin/Onboard", {"name": "ana", "role": "member"}); grpc("Admin/AddAccount", {"name": "team", "secret": "sk-team", "person": "owner"})
    grpc("Admin/SetPolicy", {"id": "ana-none", "text": 'forbid (principal == Saarthi::Person::"ana", action == Saarthi::Action::"DeleteSession", resource);'})
    grpc("Labels/SetRule", {"rule": {"id": "work", "cwd": f"{D}/box/work", "labels": {"project": "app"}, "everyone": True}})
    box.start(30); lap.start(30)
    until(lambda: sum(1 for n in (grpc("Nodes/List", {}) or {}).get("nodes", []) if n.get("connected")) == 2)
    live["own"], said = spawn("box", "first"); ok("a session on the machine's own login", said == "did: first", said)
    live["work"], said = spawn("box", "first", "work"); ok("one under an account of the file", said == "did: first", said)
    live["team"], said = spawn("lap", "first", "team"); ok("one under an account of the page", said == "did: first", said)
    live["sandboxed"], said = spawn("lap", "first", "", "sandbox"); ok("one in the sandbox, by its own token", said == "did: first", said)
    done, _ = spawn("box", "to be ended", "work"); cli("ctl", "kill", *at(done))
    gone, _ = spawn("box", "to be deleted"); cli("ctl", "kill", *at(gone))
    until(lambda: sessions()[gone].get("state") == "STATE_ENDED"); ok("one deleted", grpc("Sessions/Delete", {"session": gone}))
    cli("ctl", "label", *at(live["work"]), "ticket=7")
    grpc("Sessions/SetDraft", {"session": live["work"], "text": "half a sentence"})
    global term, shell
    term = Terminal(lap, ["run", "--account", "work", "--wrapper-socket", f"{lap.home}/w.sock"])
    got = until(lambda: [s["id"] for s in sessions().values() if s.get("origin") == "ORIGIN_WRAPPED"], 20)
    ok("one under `saarthi run`, under an account", got, term.said[-300:])
    live["terminal"] = (got or [None])[0]
    shell = Terminal(lap, ["connect", "lap"]); time.sleep(3); shell.type("export HELD=yes; echo here-$HELD\n")
    ok("a shell in the holder", until(lambda: b"here-yes" in shell.said, 15), shell.said[-300:])
    checks("0.30.1")


def change_hub(to, held=()):
    before = record()
    since = time.time(); end("hub-log")
    if hub_is == 31 and to == 30:
        back()
    took = hub(to)
    print(f"  the hub was away for {time.time() - since:.1f} s, {took:.1f} of it to start")
    kept(before, f"0.{to}")


def at_work(name):
    """In the middle of a turn, which asks the API after what comes next."""
    code, said = cli("ctl", "prompt", *at(live[name]), "slow one")
    until(lambda: (sessions().get(live[name]) or {}).get("state") == "STATE_BUSY", 10)
    return code == 0


def and_ends(name):
    got = until(lambda: sessions()[live[name]].get("lastReply") == "did: slow one", 45)
    ok(f"{name}: the turn that it was at ends as it would have", got, sessions()[live[name]].get("lastReply"))


def shells():
    return len((grpc("Nodes/Shells", {"node": "lap"}, quiet=True) or {}).get("shells", []))


def change_node(m, to, held=None):
    before = record()
    runs = [sid for sid, s in sessions().items() if s.get("node") and s.get("origin") == "ORIGIN_SPAWNED" and s.get("state") != "STATE_ENDED" and m.file(s["harnessSession"])]
    had = shells()
    m.stop(); m.start(to)
    until(lambda: any(n["name"] == m.name and n.get("connected") for n in (grpc("Nodes/List", {}) or {}).get("nodes", [])), 30)
    time.sleep(3)
    now = sessions()
    print(f"  of {len(runs)} headless sessions there {sum(1 for r in runs if now[r].get('state') == 'STATE_ENDED')} ended with the node")
    for r in runs:
        name = next((k for k, v in live.items() if v == r), None)
        if name and now[r].get("state") == "STATE_ENDED":
            account = {"own": ["--own-login"], "sandboxed": ["--own-login"], "work": ["--account", "work"], "team": ["--account", "team"]}[name]
            code, said = cli("ctl", "resume", *at(r), "back", *account)
            ok(f"{name} is gone on with", code == 0 and until(lambda: sessions()[r].get("lastReply") == "did: back", 30), said + " " + str(sessions()[r].get("lastReply")))
    if m is lap:
        ok("the shells are there still", shells() == had, f"{had}, now {shells()}")
        n = str(time.time()); again = Terminal(lap, ["connect", "lap"]); time.sleep(2); again.type(f"echo new-{n[-4:]}\n")
        ok("and another opens", until(lambda: f"new-{n[-4:]}".encode() in again.said, 15), again.said[-200:]); again.close()
    kept(before, f"{m.name} at 0.{to}")


def stops(name):
    if os.environ.get("UNTIL") == name:
        print(f"\nleft running: hub {AT}, {D}"); os._exit(0)


def cleanup():
    for t in (globals().get("term"), globals().get("shell")):
        t and t.close()
    for name in list(procs):
        try:
            end(name)
        except Exception:
            pass
    # The holder that a node started stays when the node goes; here nothing is to.
    for l in subprocess.run(["ps", "-axo", "pid=,command="], capture_output=True, text=True).stdout.splitlines():
        if D in l and "rehearse" not in l:
            os.kill(int(l.split()[0]), signal.SIGTERM)


try:
    seed(); stops("seed")
    if os.environ.get("UNTIL") == "record":
        for name in ("box", "lap", "hub-log"):
            end(name)
        db = sqlite3.connect(DB); db.execute("PRAGMA wal_checkpoint(TRUNCATE)"); db.close()
        for f in ("hub.db", "nodes", "clients", "accounts"):
            shutil.copy(f"{D}/hub/{f}", os.environ["RECORD"])
        cleanup(); shutil.rmtree(D, ignore_errors=True); os._exit(0)
    if ORDER == "hub":
        step("1. the hub at 0.31, while two sessions wait at a request")
        a, b = asks(live["own"], "ask over"), asks(live["terminal"], "ask over"); at_work("team")
        change_hub(31); and_ends("team")
        for name, rid in (("own", a), ("terminal", b)):
            now = pending(live[name])
            ok(f"{name}: the request that was held is open", now, rid)
            ok(f"{name}: and is allowed", now and allow(now, live[name], "over") is True, sessions()[live[name]].get("lastReply"))
        checks("hub 0.31"); stops("1")
        step("1, back: the hub at 0.30.1"); change_hub(30); checks("back")
        step("1, there again"); end("hub-log"); there_again(); hub(31); checks("again")
        step("2. box at 0.31, while a session of its waits"); asks(live["own"], "ask node"); change_node(box, 31); checks("box"); stops("2")
        step("2, back: box at 0.30.1"); change_node(box, 30); checks("back")
        step("2, there again"); change_node(box, 31); checks("again")
        step("3. lap at 0.31, while its terminal waits"); asks(live["terminal"], "ask node"); change_node(lap, 31); stops("3a")
        time.sleep(2)
        if b"dialog: allow" in term.said:
            print("  the terminal fell back to its own dialog"); term.type("y")
        checks("lap"); stops("3")
        step("4. all of it back at 0.30.1, the hub first, and then a machine whose terminal is at work"); at_work("team"); change_hub(30); and_ends("team"); checks("hub back"); change_node(box, 30)
        at_work("terminal"); change_node(lap, 30); and_ends("terminal"); checks("all back")
        step("5. and all at 0.31 again, the terminal at work"); end("hub-log"); there_again(); hub(31); change_node(box, 31); at_work("terminal"); change_node(lap, 31); and_ends("terminal"); checks("the end"); stops("5")
    else:
        step("1. box at 0.31 at a hub of 0.30.1, while a session of its waits"); asks(live["own"], "ask node"); change_node(box, 31); checks("box first"); stops("1")
        step("2. lap at 0.31 too"); change_node(lap, 31); checks("nodes first"); stops("2")
        step("3. the hub, while two wait"); a, b = asks(live["own"], "ask over"), asks(live["terminal"], "ask over"); at_work("team"); change_hub(31); and_ends("team")
        for name in ("own", "terminal"):
            now = pending(live[name])
            ok(f"{name}: the request that was held is allowed", now and allow(now, live[name], "over") is True, sessions()[live[name]].get("lastReply"))
        checks("the hub last"); stops("3")
    of = [json.loads(l) for m in (box, lap) for l in open(f"{m.home}/.claude/started")]
    print("\nrequests to the API, by token:", {t: asked.count(t) for t in set(asked)})
except BaseException:
    import traceback
    traceback.print_exc(file=sys.stdout); bad.append("it broke off")
finally:
    if not os.environ.get("UNTIL") or sys.exc_info()[0]:
        cleanup()
        if os.environ.get("KEEP"):
            print(D)
        else:
            shutil.rmtree(D, ignore_errors=True)
    print(f"\n{len(bad)} BAD"); [print("  " + b) for b in bad]
