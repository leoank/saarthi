#!/usr/bin/env python3
"""EXP-20261229-7p3mmd (b), (c), (d): the same configuration at a terminal. Its menu is read from the top to the end and nothing in it is
taken; a second one is asked beside it meanwhile. Then the folder that nobody trusts."""
import re, sys
from world import *

NO_TRAFFIC = {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
QUIET = ["--no-session-persistence", "--strict-mcp-config", "--settings"]


class Terminal:
    def __init__(self, w, *args, env={}):
        given = {**w.env, **env, "TERM": "xterm-256color", "HOME": HOME, "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "TMPDIR": f"{ROOT}/tmp", "LANG": "en_US.UTF-8", "USER": "tester", "SHELL": "/bin/bash"}
        self.sock = f"{w.root}/t.sock"
        cmd = ["/usr/bin/env", "-i", *[f"{k}={v}" for k, v in given.items()], "/usr/bin/sandbox-exec", "-D", f"ROOT={ROOT}", "-f", f"{HERE}/../35-pi/confine.sb", CLAUDE, *args]
        self.tmux("-f", "/dev/null", "new-session", "-d", "-x", "150", "-y", "60", "-c", w.work, *cmd)
        self.pid = int(self.tmux("display", "-p", "#{pid}"))

    def tmux(self, *a):
        return subprocess.run(["tmux", "-S", self.sock, *a], check=True, capture_output=True, text=True).stdout

    def keys(self, *k, wait=0.3):
        self.tmux("send-keys", *k)
        time.sleep(wait)

    def screen(self):
        return self.tmux("capture-pane", "-p")

    def until(self, words, secs=20):
        for _ in range(secs * 5):
            if words in self.screen():
                return True
            time.sleep(0.2)
        return False

    def menu(self):
        """All names that the menu shows on the way down, and the first line of each."""
        self.keys("/", wait=1.5)
        out, still = {}, 0
        while still < 45 and len(out) < 400:
            had = len(out)
            for l in self.screen().splitlines():
                m = re.match(r"^\s*[❯›>]?\s*/(\S+)( .*)?$", l)
                if m and not l.lstrip().startswith("❯ /\u00a0"):
                    out.setdefault(m[1], (m[2] or "").strip())
            still = still + 1 if len(out) == had else 0
            self.keys("Down", wait=0.06)
        self.keys("Escape")
        self.keys("C-u")
        return out

    def end(self):
        self.tmux("kill-server")


def traps():
    return sorted(set(l.strip() for l in open(TRAPS))) if os.path.exists(TRAPS) else []


w = World("menu")
t = Terminal(w, "--model", "claude-sonnet-5-6")
note("it is up", t.until("? for shortcuts") or t.screen())
time.sleep(4)
note("traps of the session at the terminal itself", traps())
theirs = t.menu()
print("\n== the menu at the terminal")
note(f"{len(theirs)} names", sorted(theirs))
print(t.screen())
for what, off in [("hooks off", {"disableAllHooks": True}), ("and apiKeyHelper null", {"disableAllHooks": True, "apiKeyHelper": None}), ("and apiKeyHelper empty", {"disableAllHooks": True, "apiKeyHelper": ""})]:
    r = second(w, *QUIET, json.dumps(off), env=NO_TRAFFIC, lingers=2, ends="term")
    shown("beside it: " + what, r)
ours = {re.sub(r"^(.*?):(.*) \(MCP\)$", r"mcp__\1__\2", n) for n in r["commands"]}
print("\n== side by side")
note("at the terminal alone", sorted(theirs.keys() - ours))
note("in the list alone", sorted(ours - theirs.keys()))
id = "aaaaaaaa-0000-4000-8000-000000000001"
r = second(w, "--session-id", id, *QUIET, json.dumps(off), env=NO_TRAFFIC, ends="term")
note("with an id of ours it is in sessions/ as", [re.search(r'"sessionId":"([^"]*)', v)[1] for k, v in r["registry"].items() if k.endswith(".json")])
print("\n== with what a person or a project may set for Bedrock and for telemetry")
cloud = {"CLAUDE_CODE_USE_BEDROCK": "1", "AWS_REGION": "us-east-1", "CLAUDE_CODE_ENABLE_TELEMETRY": "1", "OTEL_METRICS_EXPORTER": "otlp", "OTEL_LOGS_EXPORTER": "otlp",
         "OTEL_EXPORTER_OTLP_PROTOCOL": "http/json", "OTEL_EXPORTER_OTLP_ENDPOINT": URL, "OTEL_METRIC_EXPORT_INTERVAL": "500", "OTEL_LOGS_EXPORT_INTERVAL": "500"}
all_off = {**off, "awsAuthRefresh": "", "awsCredentialExport": "", "otelHeadersHelper": "", "env": {"CLAUDE_CODE_ENABLE_TELEMETRY": "0"}}
theirs_now = json.load(open(f"{w.work}/.claude/settings.json"))
for where in ("its environment", "the project's settings"):
    if where != "its environment":
        put(f"{w.work}/.claude/settings.json", {**theirs_now, "env": {**theirs_now["env"], **cloud}})
    for what, now in [("off as above", off), ("all of it off", all_off)]:
        shown(f"set in {where}, {what}", second(w, *QUIET, json.dumps(now), env={**NO_TRAFFIC, **(cloud if where == "its environment" else {})}, lingers=4, ends="term"), r)
put(f"{w.work}/.claude/settings.json", theirs_now)
note("the trap of git's own works at all", [subprocess.run(["/usr/bin/git", "-C", w.work, "status"], capture_output=True).returncode, "fsmonitor of the repository" in traps()])
t.keys("/resume", wait=1)
t.keys("Enter", wait=3)
print("\n== /resume")
print(re.sub(r"\n\s*\n+", "\n", t.screen()))
t.keys("Escape")
t.end()

print("\n== a folder that nobody trusts, at a terminal")
w = World("strange", trusted=False)
n = len(traps())
open(TRAPS, "w").close()
t = Terminal(w)
t.until("trust")
time.sleep(3)
print(re.sub(r"\n\s*\n+", "\n", t.screen())[:900])
note("in sessions/", os.listdir(f"{w.config}/sessions") if os.path.exists(f"{w.config}/sessions") else "nothing")
note("traps", traps() or "none")
t.end()
