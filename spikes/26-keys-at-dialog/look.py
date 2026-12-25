#!/usr/bin/env python3
"""look.py <root>: each turn of session.py as what came and when, and what the registry said while a dialog waited."""
import glob, json, sys

for path in sorted(glob.glob(f"{sys.argv[1]}/*/log.jsonl")):
    ev = [json.loads(l) for l in open(path)]
    print("==", path.split("/")[-2])
    says = [i for i, d in enumerate(ev) if d["ev"] == "say"]
    status = None
    for d in ev[: says[0]]:
        status = d["entry"] if d["ev"] == "status" else status
    for a, b in zip(says, says[1:] + [len(ev)]):
        turn, t0 = ev[a:b], ev[a]["t"]
        print(f"-- {ev[a]['what']}; the registry says {status}")
        for d in turn[1:]:
            what = {"hook": lambda: f"hook {d['name']} {d['tool'] or d['kind'] or ''}{' (the typed prompt)' if d.get('ours') else ''}", "reply": lambda: f"  the hook answers {d['what']}", "key": lambda: f"  key: {d['what']}",
                    "status": lambda: f"REGISTRY {d['entry']}", "line": lambda: f"line {d['type']} {d['sub']}{' MARKER' if d['marker'] else ''}", "missing": lambda: d["what"], "end": lambda: "== " + d["what"]}[d["ev"]]()
            print(f"{d['t'] - t0:8.2f}  {what}")
            status = d["entry"] if d["ev"] == "status" else status
