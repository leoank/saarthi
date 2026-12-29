#!/usr/bin/env python3
"""EXP-20261229-26appq: what Pi over RPC does with a line that begins with a slash, started as the node starts it but without its gate."""
from pi_common import begin, note, tries

p = begin("pi")
print("== what it lists")
for c in p.ask("get_commands")["data"]["commands"]:
    note({k: c.get(k) for k in ("name", "description", "source", "sourceInfo", "location")})
tries(p, "do: say one")
for text in ["/compact", "/compact keep the numbers", "/model", "/model anthropic/claude-opus-5", "/settings", "/skill:mine", "/skill:mine and more", "/greet Ada",
             "/skill:theirs", "/project", "/nosuchthing", "/etc/hosts is wrong", "/mcp", " /skill:mine"]:
    tries(p, text, 4)
for more in [{}, {"customInstructions": "keep the numbers"}, {}]:
    tries(p, "", 2, "compact", **more)
tries(p, "do: say after it")
p.close()

p = begin("pi-empty")
tries(p, "", 2, "compact")
p.close()

p = begin("pi-at-work")
tries(p, "do: say one")
at = len(p.seen)
p.ask("prompt", message="do: slow 5 a long answer ;; echo", streamingBehavior="steer")
p.until(lambda v: v.get("type") == "message_update", 10, at)
tries(p, "", 10, "compact")
at = len(p.seen)
p.ask("prompt", message="do: slow 5 another long answer ;; echo", streamingBehavior="steer")
p.until(lambda v: v.get("type") == "message_update", 10, at)
tries(p, "/skill:mine", 12)
# A prompt while it compacts.
me = {"id": "x1", "type": "compact"}
at = len(p.seen)
p.say(me)
tries(p, "do: say beside it", 8)
note("the compact beside it", p.until(lambda v: v.get("id") == "x1", 5, at)[0])
p.close()
