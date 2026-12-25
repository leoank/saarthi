#!/usr/bin/env python3
"""EXP-20261225-1brvhb: run 2 again with the open call given a result by the restore, onto ghost001; and where it was,
two calls at once with one result in, the second call made up from the first. Two turns. SOURCE as for run 2."""
import glob
from forks import *

src = Place("rogue", os.environ["SOURCE"])
cwd0 = f"{src.home}/src/app"
for path in glob.glob(f"{src.cfg}/projects/*/*.jsonl"):
    if "saarthi-fork" not in open(path).read():
        sid0, lines0 = os.path.basename(path)[:-6], hub_lines(open(path).read())
block = lambda l, t: next((b for b in json.loads(l).get("message", {}).get("content", []) if isinstance(b, dict) and b.get("type") == t), None)
call = next(i for i, l in enumerate(lines0) if block(l, "tool_use"))
cut = lines0[: call + 1]
was = standing(src, cwd0)
fork_to("an open call, onto ghost001", [(src, cwd0, sid0, cut)], was, ghost, json.loads(cut[-1])["uuid"])

second = json.loads(cut[-1])
second["parentUuid"], second["uuid"] = second["uuid"], new_id()
second["message"]["content"] = [{"type": "tool_use", "id": "toolu_01" + "A" * 22, "name": "Bash", "input": {"command": "sleep 9; echo LATE"}}]
two = cut + [dumps(second), lines0[call + 1]]
print("two calls and the first one's result:", [json.loads(l)["type"] for l in two[-3:]], block(two[-1], "tool_result")["content"], flush=True)
fork_to("two calls, one result in, where it was", [(src, cwd0, sid0, two)], was, src, json.loads(two[-1])["uuid"])
ghost.sh(f"rm -rf {ghost.root}")
