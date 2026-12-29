#!/usr/bin/env python3
"""EXP-20261229-3jbtdk: whether a question in the middle of a turn ends the watch of the folders; and a server with an odd name."""
import time

from claude_common import *


def in_a_turn(p, ask):
    at = len(p.seen)
    p.say({"type": "user", "message": {"role": "user", "content": "do: slow 3 a long answer"}})
    p.until(lambda v: v.get("type") == "stream_event", 10, at)
    if ask:
        asks(p)
    p.until(lambda v: v.get("type") == "result", 20, at)


for round in range(3):
    all = []
    for what in ("asked in a turn", "not asked", "in a turn, not asked", "asked in a turn, with a server"):
        p = begin(f"{what.replace(' ', '-').replace(',', '')}-{round}", 0 if "server" in what else None)
        says(p, "do: say one")
        if "turn" in what:
            in_a_turn(p, "not" not in what)
        all.append((what, p))
    # One in a folder that is there, and one in a folder that is made for it.
    for name in (f"added{round}",):
        put(f"{CONFIG}/skills/{name}/SKILL.md", f"---\nname: {name}\ndescription: Came later\n---\nx\n")
        put(f"{WORK}/.claude/commands/{name}-file.md", "---\ndescription: Came later too\n---\nx\n")
    time.sleep(5)
    for what, p in all:
        got = names(asks(p)[0])
        says(p, "do: say two")
        note(round, what, "skill", f"added{round}" in got, "file", f"added{round}-file" in got, "init", f"added{round}" in init(p)[-1]["slash_commands"])
        p.close(3)

put(f"{ROOT}/odd.mcp.json", json.dumps({"mcpServers": {"my.notes of-x": {"type": "stdio", "command": PYTHON, "args": [f"{ROOT}/mcp.py", "0"]}}}))
p = begin("odd", None, "--mcp-config", f"{ROOT}/odd.mcp.json")
says(p, "do: say one")
for wait in (0, 1, 3):
    time.sleep(wait)
    note(f"{wait} s on", [x for x in asks(p)[0]["response"]["commands"] if "recall" in x["name"]])
note("init", [x for x in init(p)[-1]["slash_commands"] if "recall" in x])
p.close()
