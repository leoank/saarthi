#!/usr/bin/env python3
"""EXP-20261225-cyez13: the three programs in containers of distributions without Nix, driven from outside. Runs in a Nix build
(try.nix): try.py <programs> <what> <image>=<docker archive>...; <what> is `list` (the plan's step 3), `tailnet` (4, beside a
control server) or `rate` (5). Prints a line a step and a ===RESULT=== for each image."""
import concurrent.futures, fcntl, http.client, json, os, pty, select, shutil, signal, sqlite3, ssl, struct, subprocess, sys, tarfile, termios, time, urllib.request

programs, what, images = sys.argv[1], sys.argv[2], [a.split("=", 1) for a in sys.argv[3:]]
CLAUDE = """#!/bin/sh
while IFS= read -r line; do
  echo "$line" >> /work/claude.log
  case "$line" in *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;; esac
done
"""


def unpack(archive, root):
    """The image's layers as a directory, with no whiteouts, as these images have one layer."""
    with tarfile.open(archive) as t:
        for layer in json.load(t.extractfile("manifest.json"))[0]["Layers"]:
            with tarfile.open(fileobj=t.extractfile(layer)) as l:
                l.extractall(root, members=[m for m in l if not m.isdev()], filter=lambda m, _: m.replace(mode=(m.mode or 0) | 0o700, deep=False) if m.isdir() else m)


class Box:
    """One image as a root, and what is started in it."""

    def __init__(self, name, archive):
        self.name, self.root, self.work, self.procs = name, os.path.abspath(f"{name}.root"), os.path.abspath(f"{name}.work"), []
        os.makedirs(self.root); os.makedirs(self.work)
        unpack(archive, self.root)
        for d in ("opt/saarthi", "work", "proc", "dev", "tmp"):
            os.makedirs(f"{self.root}/{d}", exist_ok=True)
        for f, text, mode in (("claude", CLAUDE, 0o755), ("node-tokens", "box ntok\n", 0o600), ("client-tokens", "me ctok\n", 0o600),
                              ("node-token", "ntok\n", 0o600), ("client-token", "ctok\n", 0o600)):
            open(f"{self.work}/{f}", "w").write(text); os.chmod(f"{self.work}/{f}", mode)
        os.makedirs(f"{self.work}/home/.claude"); os.makedirs(f"{self.work}/src/repo")

    def argv(self, *command, env={}):
        e = {"HOME": "/work/home", "SHELL": "/bin/sh", "PATH": "/opt/saarthi:/usr/local/bin:/usr/bin:/bin", "TERM": "xterm-256color",
             "SAARTHI_DIRECT": "true", "SAARTHI_HUB": "http://127.0.0.1:7700", "SAARTHI_TOKEN_FILE": "/work/client-token", **env}
        return ["bwrap", "--unshare-user", "--uid", "0", "--gid", "0", "--die-with-parent", "--bind", self.root, "/", "--ro-bind", programs, "/opt/saarthi",
                "--bind", self.work, "/work", "--dev", "/dev", "--ro-bind", "/proc", "/proc", "--tmpfs", "/tmp", "--clearenv",
                *[x for k, v in e.items() for x in ("--setenv", k, v)], "--chdir", "/work", *command]

    def run(self, *command, stdin="", env={}, timeout=60):
        try:
            r = subprocess.run(self.argv(*command, env=env), input=stdin, capture_output=True, text=True, timeout=timeout)
            return r.returncode, r.stdout.strip(), r.stderr.strip()
        except subprocess.TimeoutExpired as e:
            return 124, (e.stdout or b"").decode(), (e.stderr or b"").decode()

    def start(self, log, *command, env={}):
        p = subprocess.Popen(self.argv(*command, env=env), stdin=subprocess.DEVNULL, stdout=open(f"{self.work}/{log}", "w"), stderr=subprocess.STDOUT)
        self.procs.append(p)
        return p

    def log(self, name):
        return open(f"{self.work}/{name}", errors="replace").read()

    def end(self):
        for p in self.procs:
            p.terminate()
        for p in self.procs:
            try: p.wait(10)
            except subprocess.TimeoutExpired: p.kill(); p.wait()
        shutil.rmtree(self.root, ignore_errors=True)


def until(f, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            if v := f():
                return v
        except Exception:
            pass
        time.sleep(0.1)
    return None


def on_a_pty(argv, script):
    """What a terminal shows of argv: `script` is (wait for this, then type this) pairs; the text, and whether all came."""
    pid, fd = pty.fork()
    if pid == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        os.execvp(argv[0], argv)
    seen, got = b"", True

    def read(text, secs):
        nonlocal seen
        end, start = time.time() + secs, len(seen)
        while time.time() < end:
            if select.select([fd], [], [], 0.1)[0]:
                try: data = os.read(fd, 65536)
                except OSError: return text is None
                if not data: return text is None
                seen += data
            if text is not None and text in seen[start:]: return True
        return False

    for wait, keys in script:
        got = read(wait, 15) and got
        if keys: os.write(fd, keys)
    time.sleep(0.5)
    os.kill(pid, signal.SIGHUP); os.close(fd); os.waitpid(pid, 0)
    return got, seen


class Steps(dict):
    def __init__(self, name): self.name = name

    def add(self, step, ok, said=""):
        self[step] = bool(ok)
        print(f"{self.name:14} {'ok  ' if ok else 'FAIL'} {step:28} {str(said)[-300:]!r}", flush=True)
        return ok


def hub_and_node(box, hub=(), node=(), env={}, address="http://127.0.0.1:7700"):
    box.start("hub.log", "saarthi-hub", "--listen", "127.0.0.1:7700", "--db", "/work/hub.db", "--node-tokens", "/work/node-tokens",
              "--client-tokens", "/work/client-tokens", *hub, env=env)
    if not until(lambda: "hub serving" in box.log("hub.log")):
        return False
    if address != "http://127.0.0.1:7700" and not until(lambda: "aul" in box.log("hub.log") or "ailnet" in box.log("hub.log"), 60):
        return False
    box.start("node.log", "saarthi-node", "serve", "--hub", address, "--token-file", "/work/node-token", "--name", "box", "--state-dir", "/work/state",
              "--shells-socket", "/work/shells.sock", "--claude", "/work/claude", "--spawn-root", "/work/src", "--terminal", *node, env=env)
    return True


def linked(box, secs=20):
    return until(lambda: [l for l in box.run("saarthi", "ctl", "nodes")[1].splitlines() if " connected" in l], secs)


def the_list(box):
    s = Steps(box.name)
    said = [box.run(p, "--version") for p in ("saarthi", "saarthi-node", "saarthi-hub")]
    if not s.add("--version", all(c == 0 for c, _, _ in said), [(c, o or e) for c, o, e in said]):
        return s
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", f"{box.work}/tls.key", "-out", f"{box.work}/tls.crt",
                    "-days", "2", "-subj", "/CN=localhost"], check=True, capture_output=True)
    if not s.add("the hub serves", hub_and_node(box, ("--admin-listen", "127.0.0.1:7443", "--admin-origin", "https://localhost:7443",
                 "--admin-cert", "/work/tls.crt", "--admin-key", "/work/tls.key")), box.log("hub.log")):
        return s
    if not s.add("the node is linked", linked(box), box.run("saarthi", "ctl", "nodes")[1:] + (box.log("node.log"),)):
        return s
    c, o, e = box.run("saarthi", "connect", "box", "head -2 /etc/os-release; exit 7")
    s.add("connect: a command", c == 7 and "NAME" in o, (c, o, e))
    got, seen = on_a_pty(box.argv("saarthi", "connect", "box"), [(b"# ", b"echo ma''rk; tty\n"), (b"mark", None), (b"# ", None)])
    s.add("a shell", got, seen)
    c, o, e = box.run("saarthi", "connect", "--list", "box")
    s.add("it is kept", c == 0 and o, (c, o, e))
    got, seen = on_a_pty(box.argv("saarthi", "connect", "--attach", "--", "box"), [(b"mark", b"exit\n"), (None, None)])
    s.add("taken up with its screen", got or b"mark" in seen, seen)
    c, o, e = box.run("saarthi", "ctl", "spawn", "box", "/work/src/repo", "write the tests")
    id = o.splitlines()[-1] if o else ""
    s.add("a session starts", c == 0 and id.startswith("s_"), (c, o, e))
    s.add("its prompt arrives", until(lambda: "write the tests" in box.log("claude.log")), box.run("tail", "-c", "300", "/work/claude.log")[1])
    c, o, e = box.run("saarthi", "ctl", "prompt", "box", id, "and run them")
    s.add("a second prompt", c == 0 and until(lambda: "and run them" in box.log("claude.log")), (c, o, e))
    s.add("it is listed", id in box.run("saarthi", "ctl", "sessions")[1])
    c, o, e = box.run("saarthi", "ctl", "kill", "box", id)
    s.add("it ends", c == 0 and until(lambda: id not in box.run("saarthi", "ctl", "sessions")[1]), (c, o, e))
    def page():
        ctx = ssl.create_default_context(cafile=f"{box.work}/tls.crt")
        ctx.check_hostname = False
        with urllib.request.urlopen("https://localhost:7443/", context=ctx, timeout=5) as r:
            return r.status, r.read(80)
    s.add("the admin page over TLS", until(page, 5), until(page, 1))
    return s


def tailnet(box):
    s = Steps(box.name)
    shutil.copy(os.environ["SAARTHI_TAILNET_AUTHKEY_FILE"], f"{box.work}/key")
    env = {k: os.environ[k] for k in ("TS_CONTROL_URL", "TS_NO_LOGS_NO_SUPPORT")}
    n = f"{what}-{box.name}"
    ok = hub_and_node(box, ("--tailnet", "home=/work/key", "--tailnet-hostname", f"hub-{n}"),
                      ("--tailnet", "--tailnet-authkey-file", "/work/key", "--tailnet-hostname", f"node-{n}"), env, f"http://hub-{n}:7700")
    s.add("the hub starts", ok, box.log("hub.log"))
    s.add("the node links over the tailnet", ok and linked(box, 90), box.log("hub.log")[-150:] + (box.log("node.log")[-150:] if ok else ""))
    return s


def rate(box, count=20000, at_once=8):
    s = Steps(box.name)
    if not s.add("linked", hub_and_node(box) and linked(box), box.log("hub.log")):
        return s
    rates = []
    for turn in range(3):
        def held():
            with sqlite3.connect(f"file:{box.work}/hub.db?mode=ro", uri=True) as db:
                return db.execute("select count(*) from events").fetchone()[0]
        before, start = held(), time.time()
        def post(n):
            c = http.client.HTTPConnection("127.0.0.1", 7777, timeout=60)
            for i in range(n, count, at_once):
                c.request("POST", "/hook", said(i), {"content-type": "application/json"})
                c.getresponse().read()
        def said(i):
            return json.dumps({"session_id": f"00000000-0000-4000-8000-00000000000{turn}", "hook_event_name": "UserPromptSubmit", "cwd": "/work/src/repo",
                               "transcript_path": "/work/none.jsonl", "prompt": f"prompt {i} " + "x" * 500}).encode()
        with concurrent.futures.ThreadPoolExecutor(at_once) as pool:
            list(pool.map(post, range(at_once)))
        posted = time.time() - start
        until(lambda: held() - before >= count, 60)
        rates.append(round((held() - before) / (time.time() - start)))
        s.add(f"run {turn}", held() - before >= count, f"{held() - before} events, posted in {posted:.1f} s, {rates[-1]} a second")
    s["rates"] = rates
    return s


for name, archive in images:
    box = Box(name, archive)
    try:
        steps = {"list": the_list, "tailnet": tailnet, "rate": rate}[what](box)
    finally:
        box.end()
    print("===RESULT===", json.dumps({"image": name, "what": what, "ok": sum(v is True for v in steps.values()), "failed": [k for k, v in steps.items() if v is False],
                                      **({"rates": steps["rates"]} if "rates" in steps else {})}), flush=True)
