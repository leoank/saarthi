#!/usr/bin/env python3
"""EXP-20261229-3jbtdk: what turns the watch of the folders on, what `commands_changed` has, and what each command of Claude's own does here."""
import time

from claude_common import *

print("\n=== H10: what is added, by when and how the session was asked")
early, late, planned, never = begin("early"), begin("later"), begin("planned"), begin("never")
brief("early", asks(early))
for p in (early, late, planned, never):
    says(p, "do: say one")
brief("later", asks(late))
brief("planned", asks(planned))
asks(planned, "set_permission_mode", mode="plan")
at = {p.sid: len(p.seen) for p in (early, late, planned, never)}
put(f"{CONFIG}/skills/added/SKILL.md", "---\nname: added\ndescription: Came later\n---\ndo: say the added one\n")
time.sleep(5)
for who, p in (("early", early), ("later", late), ("planned", planned), ("never", never)):
    note(who, "of itself", kinds(p.seen[at[p.sid]:]))
    says(p, "do: say two")
    note("in the next init", "added" in init(p)[-1]["slash_commands"], "in initialize", "added" in names(asks(p)[0]), "and it runs", (says(p, "/added") or {}).get("result"))
note("reload-skills in the one asked later", (says(late, "/reload-skills") or {}).get("result"), "added" in names(asks(late)[0]))
for p in (late, planned, never):
    p.close()

print("\n=== H11")
c = [v for v in early.seen if v.get("subtype") == "commands_changed"]
note(len(c), {k: (len(v) if isinstance(v, list) else v) for k, v in c[-1].items()} if c else "none")
same = {x["name"]: x for x in asks(early)[0]["response"]["commands"]}
note("as initialize has them", c and {x["name"]: x for x in c[-1]["commands"]} == same)
early.close()

print("\n=== H13")
put(f"{ROOT}/odd.mcp.json", json.dumps({"mcpServers": {"my.notes of-x": {"type": "stdio", "command": PYTHON, "args": [f"{ROOT}/mcp.py", "0"]}}}))
p = begin("odd", None, "--mcp-config", f"{ROOT}/odd.mcp.json")
says(p, "do: say one")
note("initialize", [x for x in asks(p)[0]["response"]["commands"] if "MCP" in x["name"]], "init", [x for x in init(p)[-1]["slash_commands"] if "mcp__" in x])
p.close()

print("\n=== H12: Claude's own, one by one, each in a session of its own")
for x in sorted(same.values(), key=lambda c: c["name"]):
    if x["name"] in ("mine", "added", "greet", "project", "deep:er", "theirs"):
        continue
    p = begin("own-" + x["name"])
    says(p, "do: say one")
    had, at = len(log()), len(p.seen)
    r = says(p, "/" + x["name"], 8)
    new = {v["session_id"] for v in p.seen[at:] if v.get("session_id")} - {p.sid}
    asked = [e["said"][-1][1][:60] for e in log()[had:] if e.get("said")]
    print(json.dumps({k: v for k, v in x.items() if k != "name"})[:420])
    note("/" + x["name"], "NO RESULT" if not r else [r["subtype"], (r.get("result") or "")[:160], r.get("num_turns")], "model asked: " + str(len(asked)), "ANOTHER SESSION" if new else "", "" if p.p.poll() is None else "IT ENDED")
    p.close(3)
