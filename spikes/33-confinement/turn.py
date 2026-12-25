#!/usr/bin/env python3
"""In the machine of vm.nix: one stream-json session of real claude in a box, driven over its stdin as the node drives
one. turn.py <direct|mxc|tun|forwarder> <the API's socket> <turn|interrupt>: a turn with a tool, or one that is interrupted in a
tool; hooks over a unix socket; what claude writes of its own pid. The last line is a result in JSON."""
import glob, json, os, shutil, signal, socketserver, subprocess, sys, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
way, api, what = sys.argv[1:4]
ROOT = tempfile.mkdtemp(prefix="t33.", dir=os.path.expanduser("~"))
STATE, WORK = f"{ROOT}/state", f"{ROOT}/work"
for d in ("claude", "tmp", "home"):
    os.makedirs(f"{STATE}/{d}")
os.makedirs(WORK)
hooks, out = [], []


class H(socketserver.StreamRequestHandler):
    def handle(self):
        size = 0
        while (h := self.rfile.readline()) not in (b"\r\n", b""):
            if h.lower().startswith(b"content-length:"):
                size = int(h.split(b":")[1])
            if h.lower().startswith(b"expect:"):
                self.wfile.write(b"HTTP/1.1 100 Continue\r\n\r\n")
        hooks.append(json.loads(self.rfile.read(size))["hook_event_name"])
        self.wfile.write(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}")


srv = socketserver.ThreadingUnixStreamServer(f"{STATE}/hook.sock", H)
threading.Thread(target=srv.serve_forever, daemon=True).start()
hook = [{"hooks": [{"type": "command", "timeout": 10, "command": 'curl -s --max-time 5 --unix-socket "$SAARTHI_HOOK_SOCK" -X POST --data-binary @- http://hook/hook'}]}]
events = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Stop", "SessionEnd"]
json.dump({"hooks": {e: hook for e in events}, "permissions": {"allow": ["Bash", "WebFetch"]}}, open(f"{STATE}/claude/settings.json", "w"))
p = {"network": "none", "cwd": WORK, "readwrite": [STATE, WORK, api], "readonly": ["/nix/store", "/run/current-system"], "denied": [],
     "env": {"PATH": "/run/current-system/sw/bin:/usr/bin:/bin", "HOME": f"{STATE}/home", "USER": "tester", "TERM": "dumb", "TMPDIR": f"{STATE}/tmp",
             "CLAUDE_CONFIG_DIR": f"{STATE}/claude", "CLAUDE_CODE_TMPDIR": f"{STATE}/tmp", "SAARTHI_HOOK_SOCK": f"{STATE}/hook.sock",
             "CLAUDE_CODE_OAUTH_TOKEN": "saarthi-proxied", "ANTHROPIC_UNIX_SOCKET": api, "ANTHROPIC_BASE_URL": "http://api.anthropic.com"}}
claude = ["claude", "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--model", "haiku"]
if way in ("tun", "forwarder"):
    sys.path.insert(0, HERE)
    from closed import enter

    cmd = enter(way, p, claude, ROOT)
else:
    json.dump(p, open(f"{ROOT}/policy.json", "w"))
    cmd = [*{"direct": [f"{HERE}/bwrap.py"], "mxc": ["box"]}[way], f"{ROOT}/policy.json", "--", *claude]
err = open(f"{ROOT}/err", "w")
s = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=err, text=True, start_new_session=True)
threading.Thread(target=lambda: [out.append(json.loads(l)) for l in s.stdout if l.startswith("{")], daemon=True).start()


def say(v):
    s.stdin.write(json.dumps(v) + "\n"), s.stdin.flush()


def until(what, secs=90):
    end = time.time() + secs
    while not what() and time.time() < end and s.poll() is None:
        time.sleep(0.05)
    return bool(what())


results = lambda: [d for d in out if d["type"] == "result"]
user = lambda text: {"type": "user", "message": {"role": "user", "content": text}}
tool = lambda: bool(subprocess.run(["pgrep", "-f", "^python3 -c import time; time.sleep.3377"], capture_output=True).stdout)
r = {"way": way, "what": what}
extra = ("" if way in ("direct", "mxc") else " Then with Bash run exactly: curl -sS -m 10 -o /dev/null -w '%{http_code}' https://example.com/ . Then with Bash run exactly: "
         "curl -sS -m 10 https://example.org/ . Then WebFetch https://example.com/ asking for its title. A refusal of any of these is a fine result.")
t = time.time()
if what == "turn":
    say(user("With Bash, run exactly: git init -q . && git status --short --branch ." + extra + " Then answer with the single word done."))
    r["turn"] = until(results, 120) and not results()[0]["is_error"]
else:  # claude refuses a bare `sleep`
    say(user("With Bash, in the foreground, run exactly: python3 -c 'import time; time.sleep(3377)' "))
    r["tool_ran"] = until(lambda: "PreToolUse" in hooks) and until(lambda: tool(), 10)
    time.sleep(1)
r["turn_s"] = round(time.time() - t, 1)
r["registry"] = [{"file": os.path.basename(f), **{k: v for k, v in json.load(open(f)).items() if k in ("pid", "status", "messagingSocketPath")}}
                 for f in glob.glob(f"{STATE}/claude/sessions/*.json")]
r["its_pid_here"] = subprocess.run(["pgrep", "-n", "-f", "claude -p --input-format"], capture_output=True, text=True).stdout.split()
if what == "interrupt":
    say({"type": "control_request", "request_id": "stop-1", "request": {"subtype": "interrupt"}})
    r["interrupted"] = until(results, 20)
    r["answered"] = any(d["type"] == "control_response" and d["response"].get("request_id") == "stop-1" for d in out)
    time.sleep(1)
    r["tool_after"] = tool()
s.stdin.close()
try:
    r["exit"] = s.wait(15)
except subprocess.TimeoutExpired:
    os.killpg(s.pid, signal.SIGKILL)
    r["exit"] = "killed"
r["hooks"] = hooks
r["tools"] = [str(b.get("content"))[:140] for d in out if d["type"] == "user" and isinstance(d["message"]["content"], list) for b in d["message"]["content"] if b.get("type") == "tool_result"]
r["has_webfetch"] = next(("WebFetch" in d["tools"] for d in out if d.get("subtype") == "init"), None)
if way == "tun":
    enter.tun.stdin.write("\n"), enter.tun.stdin.flush()
    r["sandhi"] = json.loads(enter.tun.stdout.readline())
r["version"] = next((d.get("claude_code_version") for d in out if d.get("subtype") == "init"), None)
r["err"] = open(f"{ROOT}/err").read()[-500:]
if os.path.exists(f"{ROOT}/log.jsonl"):
    r["asked"] = sorted({"{host}:{port} {verdict}".format(**json.loads(l)) for l in open(f"{ROOT}/log.jsonl")})
print(json.dumps(r), flush=True)
if way in ("tun", "forwarder"):  # they hold ssh's output open
    [p.kill() for p in sys.modules["closed"].started]
shutil.rmtree(ROOT, ignore_errors=True)
os._exit(0)
