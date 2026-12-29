#!/usr/bin/env python3
"""EXP-20261229-7p3mmd, H14 and H15: what each command that both lists have leaves open at the terminal, typed as `saarthi run` types it,
and what becomes of a prompt after it."""
import glob, re, sys
import world
from world import *
from agent import model

src = open(f"{HERE}/menu.py").read().split('w = World("menu")')[0]
exec(compile(src, "menu.py", "exec"))
n, log = model()
w = World("opens", help=False)
put(f"{w.config}/settings.json", {"theme": "dark"})
put(f"{w.work}/.claude/settings.json", {})
w.env.update({"ANTHROPIC_BASE_URL": f"http://127.0.0.1:{n}", "HTTPS_PROXY": None, "HTTP_PROXY": None, "NO_PROXY": None, "DISABLE_AUTOUPDATER": "1", **NO_TRAFFIC})
w.env = {k: v for k, v in w.env.items() if v is not None}
t = Terminal(w, "--model", "claude-sonnet-5-6")
t.until("❯")
time.sleep(4)


def submit(text):
    t.tmux("send-keys", "-l", text)
    time.sleep(1)
    t.keys("Enter", wait=0)


def says():
    for f in glob.glob(f"{w.config}/sessions/*.json"):
        v = json.load(open(f))
        return v.get("status"), v.get("waitingFor") or ""


def last():
    return " | ".join(l.strip()[:90] for l in t.screen().splitlines() if l.strip() and "───" not in l)[-420:]


submit("do: say hello")
time.sleep(5)
note("a prompt", says(), len(log()), "requests", last())
for i, name in enumerate(sys.argv[1:] or "config model mcp effort output-style fast usage btw list-agents context autocompact reload-plugins reload-skills rename goal recap plan color".split()):
    submit(f"/{name}")
    time.sleep(3)
    print(f"\n== /{name}", flush=True)
    note(says(), last())
    if says()[0] == "idle":
        submit(f"do: say word{i}")
        time.sleep(4)
        note("a prompt after it", "reaches the model" if any(f"word{i}" in json.dumps(e.get("said") or "") for e in log()) else "IS LOST", says())
    n = 0
    while says()[0] != "idle" and n < 6:
        t.keys("Escape", wait=1)
        n += 1
    note(f"idle after {n} times Escape", says())
    t.keys("Escape", wait=0.5)
    t.keys("C-u", wait=0.3)
t.end()
