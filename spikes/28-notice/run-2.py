#!/usr/bin/env python3
"""EXP-20261225-1brvhb: the cut that run 1 missed, at a call with no result, onto ghost001 and where it was. Two turns.
SOURCE=<run 1's root on rogue>, whose first session it forks again."""
import glob
from forks import *

src = Place("rogue", os.environ["SOURCE"])
cwd0 = f"{src.home}/src/app"
for path in glob.glob(f"{src.cfg}/projects/*/*.jsonl"):
    if "saarthi-fork" not in open(path).read():
        sid0, lines0 = os.path.basename(path)[:-6], hub_lines(open(path).read())
blocks = lambda l: [b.get("type") for b in json.loads(l).get("message", {}).get("content", []) if isinstance(b, dict)]
call = next(i for i, l in enumerate(lines0) if "tool_use" in blocks(l))
cut = lines0[: call + 1]
print("the last line:", blocks(cut[-1]), "and the one after it:", blocks(lines0[call + 1]), flush=True)
was = standing(src, cwd0)
fork_to("cut at an open call, onto ghost001", [(src, cwd0, sid0, cut)], was, ghost, json.loads(cut[-1])["uuid"])
fork_to("cut at an open call, where it was", [(src, cwd0, sid0, cut)], was, src, json.loads(cut[-1])["uuid"])
ghost.sh(f"rm -rf {ghost.root}")
