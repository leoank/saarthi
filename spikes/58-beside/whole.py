#!/usr/bin/env python3
"""ADR-0119, 8: the menu of a session of the real Claude Code under `saarthi run`, in `saarthi tui`, with a hub and a node of our own as
in spikes/56-slash/whole.py. BIN has saarthi, saarthi-node and saarthi-hub."""
import os, re, sys, threading, time

FROM = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../56-slash/whole.py")
sys.argv[1:] = ["terminal"]
src = open(FROM).read().split('LONG = "do: say "')[0].replace("os.path.abspath(__file__)", "os.path.abspath(FROM)")
# What is given to it counts before what the script would set.
src = src.replace("""f'#!/bin/sh\\n{SAID}{box}""", """'#!/bin/sh\\n' + re.sub(r"export (\\\\w+)='(.*)'", r'export \\\\1="${\\\\1-\\\\2}"', SAID) + f'{box}""")
src = src.replace('start(*program, "--model"', 'start(*program, "--add-dir", f"{ROOT}/side", "--model"')
put_side = 'put(f"{ROOT}/side/.claude/commands/beside.md", "do: say of the folder beside\\n")\n'
src = src.replace("AT, HOOK = port(), port()", put_side + "AT, HOOK = port(), port()")
# At a terminal it asks for trust in a folder that is added.
src = src.replace('{WORK: {"hasTrustDialogAccepted": True}}', '{d: {"hasTrustDialogAccepted": True} for d in (WORK, f"{ROOT}/side")}')
exec(compile(src, FROM, "exec"))

SOCK = f"{ROOT}/t.sock"


def tmux(*a):
    return subprocess.run(["tmux", "-S", SOCK, *a], env={**env, "PATH": os.environ["PATH"]}, cwd=WORK, capture_output=True, text=True).stdout


def keys(*k, wait=0.5):
    tmux("send-keys", *k)
    time.sleep(wait)


def shown():
    return tmux("capture-pane", "-p")


def shows(words, secs):
    t = time.time()
    while time.time() - t < secs:
        if words in shown():
            return round(time.time() - t, 2)
        time.sleep(0.05)
    return None


def said():
    return [e["said"][-1][1][-160:] for e in log() if e.get("said")]


seen, on = {}, [True]


def watch():
    while on[0]:
        try:
            for f in os.listdir(f"{C}/sessions"):
                if f.endswith(".json"):
                    seen.setdefault(f, re.search(r'"sessionId":"([^"]*)', open(f"{C}/sessions/{f}").read())[1])
        except (OSError, TypeError):
            pass
        time.sleep(0.01)


threading.Thread(target=watch, daemon=True).start()
tmux("-f", "/dev/null", "new-session", "-d", "-x", "130", "-y", "44", f"{BIN}/saarthi", "tui")
time.sleep(4)
keys("Enter", wait=2)
print(shown())
keys("/", wait=0)
note("the menu is there after", shows("compact", 20), "s")
time.sleep(0.3)
print(shown())
keys("BSpace", wait=1)
keys("/", wait=0)
note("the second time after", shows("compact", 20), "s")
keys("BSpace", wait=0.3)
for typed, words in (("besi", ""), ("mi", ""), ("subt", "do: say of a subtask"), ("pla", ""), ("conte", "")):
    keys("-l", f"/{typed}", wait=1)
    print(f"\n== /{typed}\n" + "\n".join(l for l in shown().splitlines() if "/" in l)[-1200:])
    keys("Tab", wait=0.5)
    note("in the box", [l for l in shown().splitlines() if f"/{typed}" in l][-1:])
    if words:
        keys("-l", words)
    had = len(said())
    keys("Enter", wait=8)
    note("the model was asked", said()[had:] or "nothing")
print(shown())
note("in Claude Code's registry there were", list(seen.values()))
note("the hub has", [(s["id"], s.get("state") or s.get("status")) for s in lines(cli("ls", "--json")[1])], cli("ls")[1])
note("the wrapper's folder", os.listdir(HOME), "records", [f for _, _, fs in os.walk(f"{C}/projects") for f in fs])
on[0] = False
tmux("kill-server")
