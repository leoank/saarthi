#!/usr/bin/env python3
"""EXP-20261229-3jbtdk: what a headless Claude Code says of its commands by `initialize`, and what asking for it changes."""
import time

from claude_common import *

OURS = ("mine", "hidden", "greet", "project", "deep:er", "er", "theirs", "clear", "compact", "model", "context", "config", "help")

print("\n=== (a) before the first prompt")
p = begin("asked", 0)
r = brief("initialize", asks(p))
note("the keys", {k: type(v).__name__ for k, v in (r.get("response") or {}).items()})
all = (r.get("response") or {}).get("commands") or []
note("the keys of a command", sorted({k for c in all for k in c}))
for c in all:
    if c["name"] in OURS or "notes" in c["name"]:
        note("command", c)
note("names", names(r))
time.sleep(2)
note("what the stream said of itself", kinds(p.seen), "hooks", hooks(p), "record", records(p))
note("result", (says(p, "do: say one") or {}).get("result"))
note("init", {k: init(p)[-1].get(k) for k in ("permissionMode", "model", "mcp_servers")}, "names that only init has", sorted(set(init(p)[-1]["slash_commands"]) - set(names(r))),
     "that only initialize has", sorted(set(names(r)) - set(init(p)[-1]["slash_commands"])))
time.sleep(1)
note("stream", kinds(p.seen), "hooks", hooks(p), "record", records(p))

print("\n=== the same with nothing asked")
q = begin("not-asked", 0)
time.sleep(2)
note("result", (says(q, "do: say one") or {}).get("result"))
time.sleep(1)
note("stream", kinds(q.seen), "hooks", hooks(q), "record", records(q))

print("\n=== (b) again, and later")
brief("a second time in the one that was asked", asks(p))
brief("the first time after a turn", asks(q))
at = len(q.seen)
q.say({"type": "user", "message": {"role": "user", "content": "do: slow 4 a long answer"}})
q.until(lambda v: v.get("type") == "stream_event", 10, at)
brief("while a turn runs", asks(q))
r, _ = q.until(lambda v: v.get("type") == "result", 20, at)
note("how that turn ended", r and (r["subtype"], r.get("result")))
r, _ = asks(q, "set_permission_mode", mode="plan")
r = brief("in another mode", asks(q))
note("the turn after it", (says(q, "do: say two") or {}).get("result"), init(q)[-1]["permissionMode"], hooks(q)[-1])

print("\n=== (c) what is added while it runs")
put(f"{CONFIG}/skills/added/SKILL.md", "---\nname: added\ndescription: Came later\n---\ndo: say the added one\n")
put(f"{WORK}/.claude/commands/newer.md", "---\ndescription: Came later too\n---\ndo: say the newer one\n")
time.sleep(3)
for x, who in ((p, "asked at the start"), (q, "asked later")):
    at = len(x.seen)
    r = brief(who, asks(x))
    note("has the added skill", "added" in names(r), "the added file", "newer" in names(r), "stream meanwhile", kinds(x.seen[at:]))
    says(x, "do: say three")
    note("in init of the next turn", [w for w in ("added", "newer") if w in init(x)[-1]["slash_commands"]])
    r = brief("asked after that turn", asks(x))
    note("has", [w for w in ("added", "newer") if w in names(r)])
    note("what it does", (says(x, "/added") or {}).get("result"))
    note("subtypes of the stream", sorted({f"{v['type']}:{v.get('subtype')}" for v in x.seen}))
for x in (p, q):
    x.close()

print("\n=== a server that is late")
p = begin("late", 4)
r = brief("at once", asks(p))
note("its prompt", [c for c in r["response"]["commands"] if "notes" in c["name"]] if r["subtype"] == "success" else "")
time.sleep(6)
r = brief("after six seconds", asks(p))
note("its prompt", [c for c in (r.get("response") or {}).get("commands") or [] if "notes" in c["name"]], "stream", kinds(p.seen))
says(p, "do: say one")
r = brief("after a turn", asks(p))
note("its prompt", [c for c in (r.get("response") or {}).get("commands") or [] if "notes" in c["name"]], "in init", [c for c in init(p)[-1]["slash_commands"] if "notes" in c])
for text in ("/mcp__notes__recall a", "/notes:recall a"):
    note(text, (says(p, text) or {}).get("result"))
p.close()

print("\n=== alone: the folder is not trusted")
p = begin("alone", None, "--setting-sources", "user", "--add-dir", WORK)
r = brief("initialize", asks(p))
note("of the project", [w for w in names(r) if w in ("project", "deep:er", "er", "theirs", "newer")])
p.close()

print("\n=== (e) a hundred")
for i in range(100):
    put(f"{CONFIG}/skills/many{i}/SKILL.md", f"---\nname: many{i}\ndescription: {'long ' * 200}\n---\nx\n")
p = begin("many")
r = brief("initialize", asks(p))
note("one", next((len(c["description"]) for c in r["response"]["commands"] if c["name"].startswith("many")), None))
p.close()
