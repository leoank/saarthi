#!/usr/bin/env python3
"""EXP-20261229-3jbtdk: what Pi says of its commands over RPC by `get_commands`."""
import json, os, shutil, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [f"{HERE}/../56-slash", f"{HERE}/../35-pi"]
from pi_common import AGENT, ROOT, WORK, begin, note, put

put(f"{AGENT}/prompts/hinted.md", "---\ndescription: Has a hint\nargument-hint: <name> [how]\n---\ndo: say $1\n")
put(f"{AGENT}/prompts/bare.md", "The first line of it\nand another\n")
put(f"{AGENT}/skills/odd/SKILL.md", "---\nname: odd\ndescription: \"Says \\e[31modd\\x07\"\n---\nx\n")
shutil.copy(f"{HERE}/mcp.py", f"{ROOT}/mcp.py")
put(f"{AGENT}/mcp.json", json.dumps({"mcpServers": {"notes": {"command": "/usr/bin/python3", "args": [f"{ROOT}/mcp.py", "0"]}}}))


def asks(p, what):
    t = time.time()
    r = p.ask("get_commands")
    all = (r.get("data") or {}).get("commands") or []
    note(what, r.get("error") or "", f"{time.time() - t:.2f} s", f"{len(all)} commands", f"{len(json.dumps(r))} bytes")
    return all


p = begin("commands")
for c in asks(p, "at the start"):
    note("command", c)
p.say({"id": "long", "type": "prompt", "message": "do: slow 4 a long answer"})
p.until(lambda v: v.get("type") == "message_update", 10)
asks(p, "while a turn runs")
p.until(lambda v: v.get("type") == "agent_settled", 20)
put(f"{AGENT}/prompts/later.md", "do: say later\n")
put(f"{AGENT}/skills/later/SKILL.md", "---\nname: later\ndescription: Came later\n---\nx\n")
time.sleep(2)
p.turn("do: say two")
note("what was added is there", [c["name"] for c in asks(p, "after two were added") if "later" in c["name"]])
p.close()
for i in range(100):
    put(f"{AGENT}/skills/many{i}/SKILL.md", f"---\nname: many{i}\ndescription: {'long ' * 200}\n---\nx\n")
p = begin("many")
all = asks(p, "with a hundred")
note("one", next((len(c["description"]) for c in all if "many" in c["name"]), None))
p.close()
