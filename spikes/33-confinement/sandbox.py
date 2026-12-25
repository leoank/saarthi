"""What the scripts of phase F's experiments share: a scratch root with a short path (a unix socket's path has at most
104 bytes on macOS), the tools of tools.nix, and a profile's policy for `box` as the node makes it today
(`Profile::env` and `Profile::grants`, crates/node/src/containment.rs)."""
import atexit, json, os, shutil, signal, subprocess, tempfile, threading

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.realpath(tempfile.mkdtemp(prefix="f33.", dir="/tmp"))
started = []


def built(name):
    return subprocess.run(["nix", "build", "-f", f"{HERE}/tools.nix", name, "--no-link", "--print-out-paths"],
                          check=True, capture_output=True, text=True).stdout.split()[-1]


def start(*cmd, **kw):
    p = subprocess.Popen(cmd, start_new_session=True, **kw)
    started.append(p)
    return p


@atexit.register
def clean():
    for p in started:
        if p.poll() is None:
            os.killpg(p.pid, signal.SIGKILL)
        p.wait()
    if not os.environ.get("KEEP"):
        shutil.rmtree(ROOT, ignore_errors=True)


def profile(name):
    """A profile's state directory, as `Profile::prepare` makes it."""
    state = f"{ROOT}/{name}"
    for d in ("claude", "tmp", "home"):
        os.makedirs(f"{state}/{d}", exist_ok=True)
    os.makedirs(f"{ROOT}/work", exist_ok=True)
    return state


def policy(state, network="open", denied=(), readonly=(), readwrite=(), path=(), **env):
    p = {
        "readonly": ["/nix/store", *readonly],
        "readwrite": [state, f"{ROOT}/work", *readwrite],
        "denied": ["/private/tmp/cc-socks", *denied],
        "network": network,
        "cwd": f"{ROOT}/work",
        "env": {"PATH": ":".join([*path, "/usr/bin", "/bin", "/usr/sbin", "/sbin"]), "HOME": f"{state}/home",
                "USER": os.environ["USER"], "TERM": "dumb", "LANG": "en_US.UTF-8", "TMPDIR": f"{state}/tmp",
                "XDG_CACHE_HOME": f"{state}/home/.cache", "CLAUDE_CONFIG_DIR": f"{state}/claude",
                "CLAUDE_CODE_TMPDIR": f"{state}/tmp", **env},
    }
    fd, file = tempfile.mkstemp(suffix=".json", dir=ROOT)
    with os.fdopen(fd, "w") as f:
        json.dump(p, f)
    return file


def inside(box, policy, command, stdin="", timeout=60):
    """A shell command inside: (exit code, stdout, stderr without box's own line)."""
    try:
        r = subprocess.run([f"{box}/bin/box", policy, "--", "/bin/sh", "-c", command], input=stdin, text=True,
                           capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired as e:
        return 124, (e.stdout or b"").decode(), "timed out"
    return r.returncode, r.stdout.strip(), "\n".join(l for l in r.stderr.splitlines() if not l.startswith("box: pid")).strip()


def answers(path, what):
    """A stand-in for a session's API socket: answers any request with `what`."""
    import http.server, socketserver

    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200), self.send_header("Content-Length", str(len(what))), self.end_headers()
            self.wfile.write(what.encode())

        def address_string(self):
            return "unix"

        def log_message(self, *_):
            pass

    os.makedirs(os.path.dirname(path), exist_ok=True)
    srv = socketserver.ThreadingUnixStreamServer(path, H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()


def result(**d):
    print("===RESULT=== " + json.dumps(d), flush=True)


def account(name, cmd, policy="", stdin="", timeout=180):
    """Runs `cmd` under the node's default account through the deployed `saarthi run`: what it wrote, line by line."""
    io = f"{ROOT}/io-{name}"
    os.makedirs(io)
    if not callable(stdin):
        open(f"{io}/in", "w").write(stdin)
    else:
        os.mkfifo(f"{io}/in")
        threading.Thread(target=stdin, args=(io,), daemon=True).start()
    env = {k: os.environ[k] for k in ("HOME", "USER", "PATH")} | {
        "TERM": "xterm-256color", "LANG": "C.UTF-8", "EXP_IO": io, "EXP_CMD": json.dumps(cmd), "EXP_POLICY": policy}
    p = start("saarthi", "run", "--command", f"{HERE}/shim.py", env=env, cwd=f"{ROOT}/work", stdin=subprocess.DEVNULL,
              stdout=open(f"{io}/tty", "w"), stderr=-2)
    try:
        p.wait(timeout)
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGTERM)
    said = open(f"{io}/out").read() if os.path.exists(f"{io}/out") else ""
    err = open(f"{io}/err").read()[-600:] if os.path.exists(f"{io}/err") else open(f"{io}/tty").read()[-600:]
    return [json.loads(l) for l in said.splitlines() if l.startswith("{")], err


def claude():
    return os.path.realpath(shutil.which("claude"))
