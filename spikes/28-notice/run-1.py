#!/usr/bin/env python3
"""EXP-20261225-1brvhb: a fork onto ghost001, that one back onto rogue, and one cut inside a turn, written by
the node's code and resumed by the real claude. Four turns."""
from forks import *

sid0, cwd0 = new_id(), f"{rogue.home}/src/app"
r = rogue.turn(cwd0, "--session-id", sid0, f"Remember the word ORCHID. Then run exactly this with Bash, once: {COMMAND}\nThen reply with just: ok", "--allowedTools", "Bash")
print("source:", r.get("result") or r, flush=True)
lines0 = hub_lines(rogue.get(rogue.transcript(cwd0, sid0)))
was0 = standing(rogue, cwd0)
last = lambda lines: json.loads(lines[-1])["uuid"]

sid1, cwd1, made, after = fork_to("onto ghost001", [(rogue, cwd0, sid0, lines0)], was0, ghost, last(lines0))
own = hub_lines(after)[len(hub_lines(made)) - 1:]  # the notice, and what was said there
fork_to("and back onto rogue", [(rogue, cwd0, sid0, lines0), (ghost, cwd1, sid1, own)], standing(ghost, cwd1), rogue, last(own))

# Wrong, and kept as it ran: `stop_reason` says tool_use on the thinking's line too, so this cuts before the call.
call = next(i for i, l in enumerate(lines0) if '"tool_use"' in l and json.loads(l)["type"] == "assistant")
fork_to("cut at an open call, onto ghost001", [(rogue, cwd0, sid0, lines0[: call + 1])], was0, ghost, last(lines0[: call + 1]))
ghost.sh(f"rm -rf {ghost.root}")
