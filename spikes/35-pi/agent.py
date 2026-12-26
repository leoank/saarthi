"""What phase E's scripts share: a scratch root with a short path, the stand-in model, and an agent that is confined by
confine.sb, with a scratch home and an environment of its own, driven over JSON lines. All lines are kept, in and out."""
import atexit, json, os, shutil, signal, socket, subprocess, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.realpath(tempfile.mkdtemp(prefix="e35.", dir=os.environ.get("SPIKE_DIR", "/tmp")))
OUT = os.environ.get("YAJNA_RUN_DIR") or f"{ROOT}/out"
os.makedirs(OUT, exist_ok=True)
HOME, WORK = f"{ROOT}/home", f"{ROOT}/work"
for d in (HOME, WORK, f"{ROOT}/tmp"):
    os.makedirs(d)
started = []


@atexit.register
def clean():
    for p in started:
        if p.poll() is None:
            os.killpg(p.pid, signal.SIGKILL)
        p.wait()
    if not os.environ.get("KEEP"):
        shutil.rmtree(ROOT, ignore_errors=True)


def built(name):
    return subprocess.run(["nix", "build", "-f", f"{HERE}/tools.nix", name, "--no-link", "--print-out-paths"],
                          check=True, capture_output=True, text=True).stdout.split()[-1]


def port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def start(*cmd, **kw):
    p = subprocess.Popen(cmd, start_new_session=True, **kw)
    started.append(p)
    return p


def listening(n):
    for _ in range(200):
        with socket.socket() as s:
            if not s.connect_ex(("127.0.0.1", n)):
                return n
        time.sleep(0.05)
    raise SystemExit(f"nothing listens on {n}")


def model(name="model", *more):
    """The stand-in; its port and a function that reads its log."""
    n, log = port(), f"{ROOT}/{name}.jsonl"
    start("python3", f"{HERE}/model.py", str(n), log, *more)
    return listening(n), lambda: [json.loads(l) for l in open(log)] if os.path.exists(log) else []


def confined(cmd, env, cwd=WORK, **kw):
    given = {"HOME": HOME, "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "TMPDIR": f"{ROOT}/tmp", "LANG": "en_US.UTF-8", "TERM": "dumb", "USER": "tester", "SHELL": "/bin/bash", **env}
    return start("/usr/bin/sandbox-exec", "-D", f"ROOT={ROOT}", "-f", f"{HERE}/confine.sb", *cmd, env=given, cwd=cwd, **kw)


def shorter(v):
    if isinstance(v, dict):
        return {k: shorter(x) for k, x in v.items()}
    if isinstance(v, list):
        return [shorter(x) for x in v[:12]] + ([f"... {len(v)} in all"] if len(v) > 12 else [])
    return f"{v[:400]}... {len(v)} characters" if isinstance(v, str) and len(v) > 500 else v


class Lines:
    """A process that speaks JSON lines: `seen` is everything it said, `say` writes, `until` waits."""

    def __init__(self, name, cmd, env, cwd=WORK, spawn=confined):
        self.name, self.seen, self.t0, self.deltas = name, [], time.time(), 0
        self.kept = open(f"{OUT}/{name}.jsonl", "w", buffering=1)
        self.err = f"{ROOT}/{name}.err"
        self.p = spawn(cmd, env, cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(self.err, "w"))
        self.changed = threading.Condition()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def keep(self, way, v):
        # A long answer's pieces after the third, and the rest of a long text, say nothing new.
        delta = (v.get("assistantMessageEvent") or {}).get("type", "").endswith("_delta")
        self.deltas = self.deltas + 1 if delta else 0
        if self.deltas > 3:
            return
        v = shorter(v)
        # The scratch root's name is the one thing in it that changes for no reason.
        self.kept.write(json.dumps({"s": round(time.time() - self.t0, 3), way: v}).replace(ROOT, "ROOT") + "\n")

    def read(self):
        for line in self.p.stdout:
            try:
                v = json.loads(line)
            except ValueError:
                v = {"type": "not json", "line": line.decode(errors="replace")}
            with self.changed:
                self.keep("out", v)
                self.seen.append(v)
                self.changed.notify_all()

    def say(self, v):
        self.keep("in", v)
        self.p.stdin.write((json.dumps(v) + "\n").encode())
        self.p.stdin.flush()

    def until(self, what, secs=30, after=0):
        """The first thing said from `after` on of which `what` is true, and how much was said up to it."""
        end = time.time() + secs
        with self.changed:
            i = after
            while True:
                while i < len(self.seen):
                    if what(self.seen[i]):
                        return self.seen[i], i + 1
                    i += 1
                left = end - time.time()
                if left <= 0 or not self.reader.is_alive():
                    return None, i
                self.changed.wait(min(left, 0.5))

    def close(self, secs=10):
        try:
            self.p.stdin.close()
        except BrokenPipeError:
            pass
        try:
            return self.p.wait(secs)
        except subprocess.TimeoutExpired:
            os.killpg(self.p.pid, signal.SIGKILL)
            return "had to be killed"


checks = {}


def check(name, ok, *why):
    checks[name] = bool(ok)
    print(("holds  " if ok else "FAILS  ") + name, *[(json.dumps(w) if not isinstance(w, str) else w)[:400] for w in why], sep="  ", flush=True)


def note(*said):
    print("       ", *[(json.dumps(w) if not isinstance(w, str) else w)[:900].replace(ROOT, "ROOT") for w in said], flush=True)


def result(**more):
    print("===RESULT=== " + json.dumps({"holds": sum(checks.values()), "of": len(checks), "failed": [k for k, v in checks.items() if not v], **more}), flush=True)
