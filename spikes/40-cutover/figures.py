#!/usr/bin/env python3
"""figures.py <old's> <new's>: the statistics that ask.rs wrote down of two hubs, one against the other. Which figures differ and by how much in all; no name."""
import collections, sys

def read(p):
    return {tuple(l.split("\t")[:2]): eval(l.split("\t")[2]) for l in open(p)}

old, new = map(read, sys.argv[1:3])
names = "sessions messages input output cache_read cache_write tool_uses turns active_ms wall_ms".split()
print(f"{len(old)} and {len(new)} groups, {len(old.keys() ^ new.keys())} in one alone")
out = collections.defaultdict(lambda: [0, 0, 0])
for k in old.keys() & new.keys():
    for n, a, b in zip(names, old[k], new[k]):
        if a != b: x = out[k[0], n]; x[0] += 1; x[1] += a; x[2] += b
for (what, n), (g, a, b) in sorted(out.items()): print(f"  {what}: {n} differs in {g} groups, {a:,} and {b:,} together")
