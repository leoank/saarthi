#!/usr/bin/env python3
"""EXP-20261225-8eskt4, run 5: a session at a terminal in which an agent has reported, and a fork of it made at a terminal; then what the
fork's transcript names as its session, line by line, and what is there of the agent. forked.py <scratch dir>"""
import collections, glob, json, os
from session import AGENT, Session

a = Session("t", kind="wrapped")
a.turn(AGENT.format("echo hi", "run `echo hi` with Bash once and report its output in one sentence."), more=1, quiet=5, secs=70)
a.stop()
before = set(glob.glob(f"{a.cfg}/projects/*/*.jsonl"))
f = Session("t-forked", kind="wrapped", args=["--resume", a.sid, "--fork-session"], share=a)
f.turn("Reply with just: ok", quiet=5)
f.stop()
own = {json.loads(l).get("uuid") for l in open(next(iter(before)))}
for path in set(glob.glob(f"{a.cfg}/projects/*/*.jsonl")) - before:
    sid = os.path.basename(path)[:-6]
    seen, first, agents = collections.Counter(), [], collections.Counter()
    for l in open(path):
        v = json.loads(l)
        if "uuid" not in v:
            continue
        names = {"old": a.sid, "own": sid}
        said = next((k for k, s in names.items() if v.get("sessionId") == s), "other")
        seen[("copied" if v["uuid"] in own else "new", "sessionId", said, sorted(k for k in v if "ork" in k or "essionId" in k) and str(sorted(k for k in v if "ork" in k)))] += 1
        r = v.get("toolUseResult")
        if isinstance(r, dict) and r.get("agentId"):
            agents["starts one"] += 1
        if "<task-notification>" in l:
            agents["tells of its end"] += 1
    print("the fork's lines:", dict(seen))
    print("of agents in them:", dict(agents))
    print("agents' files beside it:", len(glob.glob(f"{path[:-6]}/subagents/*")), "beside the session it is from:", len(glob.glob(f"{next(iter(before))[:-6]}/subagents/*")))
