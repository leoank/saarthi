"""A client of `codex app-server` over stdio, in a sandbox of ours: the node's base.sb and the rules that seatbelt.rs writes, or the
arguments of bubblewrap.rs. The scratch root alone is in reach, Codex's own sandbox is off, and the model is the stand-in."""
import itertools, json, os, shutil, subprocess, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../35-pi"))
from agent import HERE as PI, HOME, ROOT, WORK, Lines, built, model, note, port, start

MAC = sys.platform == "darwin"
CODEX = os.environ.get("CODEX") or built("codex") + "/bin/codex"
BASE = os.path.join(PI, "../../crates/node/src/containment/base.sb")
CONF = f"{HOME}/.codex"
os.makedirs(CONF)
ids = itertools.count(1)
n, asked = model()
# What the box of macOS shows to be there and does not open, as it does with what lies around a session's directory.
HIDDEN = []
ENV = {"HOME": HOME, "PATH": os.environ["PATH"], "TMPDIR": f"{ROOT}/tmp", "LANG": "en_US.UTF-8", "TERM": "dumb", "USER": "tester", "SHELL": "/bin/sh", "CODEX_HOME": CONF, "SAARTHI_KEY": "dummy"}


def boxed(cmd, env, cwd, **kw):
    given = {**ENV, **env}
    if MAC:
        text = open(BASE).read() + f"""
(allow system-socket)
(allow network-outbound (remote tcp4 "localhost:*"))
(allow file-read* (subpath "/nix/store"))
(deny file-read* file-read-metadata file-write* (subpath "{os.path.expanduser('~')}"))
(allow file-read* file-read-metadata file-write* (subpath "{ROOT}"))
""" + "".join(f'(deny file-read-data file-write* (subpath "{d}"))\n' for d in HIDDEN)
        return start("/usr/bin/sandbox-exec", "-p", text, *cmd, env=given, cwd=cwd, **kw)
    out = ["bwrap", "--unshare-user", "--unshare-pid", "--unshare-ipc", "--unshare-uts", "--unshare-cgroup-try", "--die-with-parent", "--new-session", "--clearenv", "--proc", "/proc",
           "--dev", "/dev", "--tmpfs", "/tmp"]
    for k, v in given.items():
        out += ["--setenv", k, v]
    for p in ("/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/nix/store", "/run/current-system"):
        out += ["--ro-bind-try", p, p]
    return start(*out, "--bind", ROOT, ROOT, "--chdir", cwd, "--", *cmd, env=os.environ, **kw)


def config(trust="untrusted", dirs=None, **more):
    """Ours, as arguments: what a configuration file of the session's could undo is said here, which goes before it."""
    say = {
        "model": '"gpt-5.5"', "model_provider": '"saarthi"', "check_for_update_on_startup": "false", "analytics.enabled": "false",
        "model_providers.saarthi": f'{{name="saarthi", base_url="http://127.0.0.1:{n}/v1", env_key="SAARTHI_KEY", wire_api="responses"}}',
        **({"projects": "{" + ", ".join(f'"{d}"={{trust_level="{trust}"}}' for d in dirs or [WORK]) + "}"} if trust else {}), **more}
    return [a for k, v in say.items() for a in ("-c", f"{k}={v}")]


NOTES = f"{ROOT}/notes.py"
open(NOTES, "w").write('''
import json, sys
def tool(name, **more): return {"name": name, "description": "Adds a note", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}, **more}
for line in sys.stdin:
    m = json.loads(line)
    if "id" not in m: continue
    r = {}
    if m["method"] == "initialize": r = {"protocolVersion": m["params"]["protocolVersion"], "capabilities": {"tools": {}}, "serverInfo": {"name": "notes", "version": "1"}}
    elif m["method"] == "tools/list": r = {"tools": [tool("add"), tool("look", annotations={"readOnlyHint": True})]}
    elif m["method"] == "tools/call":
        open("ROOT/noted", "a").write("x"); r = {"content": [{"type": "text", "text": "NOTED"}]}
    print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}), flush=True)
'''.replace("ROOT", ROOT))


def server(mode=None):
    return {"mcp_servers.notes": f'{{command="{shutil.which("python3")}", args=["{NOTES}"]' + (f', default_tools_approval_mode="{mode}"' if mode else "") + "}"}


class Codex(Lines):
    def __init__(self, name, conf=None, cwd=WORK, env={}, login=None, **thread):
        super().__init__(name, [CODEX, "app-server", *(conf if conf is not None else config())], env, cwd, boxed)
        self.dir, self.thread, self.turn_id = cwd, None, None
        self.hello = self.ask("initialize", clientInfo={"name": "saarthi", "title": "saarthi", "version": "0"}, capabilities={"experimentalApi": True})
        self.say({"method": "initialized"})
        if login:
            self.logged = self.ask("account/login/start", **login)
        if thread.get("none"):
            return
        self.made = self.ask("thread/resume" if "threadId" in thread else "thread/start", 60, **{"cwd": cwd, "approvalPolicy": "untrusted", "approvalsReviewer": "user", "sandbox": "danger-full-access", **thread})
        self.thread = ((self.made.get("result") or {}).get("thread") or {}).get("id")

    def send(self, method, params):
        me = f"c{next(ids)}"
        at = len(self.seen)
        self.say({"id": me, "method": method, "params": params})

        def wait(secs=30):
            r, _ = self.until(lambda v: v.get("id") == me and "method" not in v, secs, at)
            return r or {"error": {"message": "no answer"}}
        return wait

    def ask(self, method, secs=30, **params):
        return self.send(method, params)(secs)

    def answer(self, request, result):
        self.say({"id": request["id"], "result": result})

    def begin(self, text, **more):
        at = len(self.seen)
        r = self.ask("turn/start", threadId=self.thread, input=[{"type": "text", "text": text}], **more)
        self.turn_id = ((r.get("result") or {}).get("turn") or {}).get("id")
        return at

    def request(self, at, secs=20):
        return self.until(lambda v: "id" in v and "method" in v, secs, at)

    def ended(self, at, secs=30):
        v, _ = self.until(lambda v: v.get("method") == "turn/completed" and v["params"]["threadId"] == self.thread, secs, at)
        return v["params"]["turn"] if v else {"status": "never ended"}

    def turn(self, step, answer=None, secs=40):
        """What it asked in a turn, each refused unless `answer` says otherwise, and how the turn ended."""
        at, seen, end = self.begin(f"do: {step} ;; echo"), [], time.time() + secs
        k = at
        while time.time() < end:
            v, k = self.until(lambda v: "method" in v and ("id" in v or v["method"] == "turn/completed" and v["params"]["threadId"] == self.thread), 1, k)
            if v and "id" in v:
                seen.append(v)
                (answer or no)(self, v)
            elif v:
                return seen, v["params"]["turn"]
        return seen, {"status": "never ended"}


def no(self, v):
    self.answer(v, {"action": "decline"} if v["method"].startswith("mcp") else {"decision": "decline"})


def yes(self, v):
    self.answer(v, {"action": "accept", "content": {}} if v["method"].startswith("mcp") else {"decision": "accept"})


def shell(command, **more):
    return "tool exec_command " + json.dumps({"cmd": command, **more})


def patch(path):
    return "tool apply_patch " + json.dumps({"raw": f"*** Begin Patch\n*** Add File: {path}\n+x\n*** End Patch\n"})


def said(who="tool"):
    return [t for w, t in asked()[-1].get("said", []) if w == who]
