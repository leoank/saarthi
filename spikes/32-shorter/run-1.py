#!/usr/bin/env python3
"""EXP-20261225-aahh6q, run 1. run-1.py program <claude's binary>: what is around each `.truncate(` and each function that takes
a message out of a transcript. run-1.py missing <copy of the hub's record, a table of ids>: which of those lines are in no transcript
of ~/.claude/projects any more, of sessions whose file is there. Ids, kinds and counts only."""
import collections, glob, json, os, re, sys

if sys.argv[1] == "program":
    b = open(sys.argv[2], "rb").read()
    seen = set()
    for m in re.finditer(rb"\.f?truncate\(|[tT]ombstone|removeMessageByU|removeTranscriptMessage", b):
        around = b[max(0, m.start() - 500):m.end() + 700]
        if b"function" in around and b"jsonl" in around or b"projects" in around or b"uuid" in around:
            key = around[400:600]
            if key not in seen and all(32 <= c < 127 or c in (9, 10) for c in around[300:900]):
                seen.add(key); print("----", m.group().decode()); print(around.decode("latin1"))
else:
    want = collections.defaultdict(dict)
    for l in open(sys.argv[2]):
        s, u, k = l.rstrip("\n").split("|"); want[s][u] = k
    n, gone, kinds, sessions = 0, 0, collections.Counter(), collections.Counter()
    for f in glob.glob(os.path.expanduser("~/.claude/projects/*/*.jsonl")):
        s = os.path.basename(f)[:-6]
        if s not in want: continue
        have = set()
        for g in [f, *glob.glob(f[:-6] + "/subagents/*.jsonl")]:
            for l in open(g, errors="replace"):
                m = re.search(r'"uuid":"([^"]+)"', l)
                have.update(re.findall(r'"uuid":"([^"]+)"', l))
        for u, k in want[s].items():
            n += 1
            if u not in have: gone += 1; kinds[k] += 1; sessions[s] += 1
    print(f"{n} lines of {len(want)} sessions looked for, {gone} gone, in {len(sessions)} sessions", dict(kinds), sorted(sessions.values(), reverse=True)[:12])
