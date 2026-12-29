#!/usr/bin/env python3
"""EXP-20261229-3jbtdk: Claude Code's own commands against the ones that crates/harness/src/claude/own.rs knows (ADR-0120): the lines
of the menu at a terminal, and what `initialize` lists. No command is run and Enter is never pressed on one: some open a page, sign
out or install."""
import re, subprocess

from claude_common import *

TMUX = ["tmux", "-S", f"{ROOT}/tmux", "-f", "/dev/null"]
OURS = open(f"{HERE}/../../crates/harness/src/claude/own.rs").read()
THEIRS = {"mine", "hidden", "greet", "project", "deep:er", "theirs"}


def tmux(*a):
    return subprocess.run([*TMUX, *a], capture_output=True, text=True).stdout


def menu():
    """Every line of the menu for a `/`, by going down it to its end: other names and what each says."""
    put(f"{CONFIG}/settings.json", json.dumps({"theme": "dark"}))
    # With nothing of whoever runs this: a session of saarthi's has its own socket there.
    given = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "TMPDIR": f"{ROOT}/tmp", "LANG": "en_US.UTF-8", "USER": "tester", "SHELL": "/bin/bash", **ENV, "HOME": HOME, "TERM": "xterm-256color"}
    sets = [f"{k}={v}" for k, v in given.items()]
    tmux("new-session", "-d", "-x", "200", "-y", "60", "-c", WORK, "/usr/bin/env", "-i", *sets, "/usr/bin/sandbox-exec", "-D", f"ROOT={ROOT}", "-f", f"{HERE}/../35-pi/confine.sb", CLAUDE,
         "--model", "claude-sonnet-5-6")
    time.sleep(8)
    tmux("send-keys", "Escape")
    time.sleep(1)
    tmux("send-keys", "-l", "/")
    time.sleep(1)
    seen, still = {}, 0
    while still < 12:
        n = len(seen)
        for l in tmux("capture-pane", "-p").split("\n"):
            m = re.match(r"^\s*[❯>]?\s*/([a-z_][\w:-]*)(?: \(([^)]*)\))?\s{2,}(.*)$", l)
            if m:
                seen.setdefault(m[1], ((m[2] or "").split(", ") if m[2] else [], m[3].strip()[:110]))
        still = 0 if len(seen) > n else still + 1
        tmux("send-keys", "Down")
        time.sleep(0.08)
    tmux("kill-server")
    return seen


kinds = dict(re.findall(r'^\s*\("([a-z_][\w-]*)", (\w+)\)', OURS, re.M))
at = {k: v for k, v in menu().items() if k not in THEIRS}
p = begin("own", None)
listed = {c["name"]: (c.get("aliases") or [], c["description"][:110]) for c in asks(p)[0]["response"]["commands"] if c.get("builtin")}
p.close()
assert len(at) > 50 and len(listed) > 30, (len(at), len(listed))
both = {**listed, **at}
names = {}
for name, (_, does) in both.items():
    for other in [name, *listed.get(name, ([],))[0], *at.get(name, ([],))[0]]:
        names.setdefault(other, does if other == name else f"is /{name}")
for name, does in sorted(names.items()):
    note(name, kinds.get(name, "NEW"), "" if name in at else "(not in the menu at a terminal)", does)
print("== NEW, not in own.rs:", " ".join(sorted(set(names) - set(kinds))) or "none")
print("== in own.rs and told by neither, as hidden ones are:", " ".join(sorted(set(kinds) - set(names))))
