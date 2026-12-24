#!/usr/bin/env python3
"""big.py <a real short transcript> <MB> <out>: its hub lines again and again to that size, each
copy with fresh uuids, chained to the copy before. Prints the source's directory."""
import sys
from fork import *

lines = [json.loads(l) for l in rebuild(hub_lines(open(sys.argv[1]).read()))]
size, last = 0, None
with open(sys.argv[3], "w") as o:
    while size < float(sys.argv[2]) * 1e6:
        ids = {d["uuid"]: new_id() for d in lines}
        for d in lines:
            d = {**d, "uuid": ids[d["uuid"]], "parentUuid": ids.get(d.get("parentUuid"), last)}
            last = d["uuid"]
            size += o.write(dumps(d) + "\n")
print(lines[0]["cwd"])
