#!/usr/bin/env python3
"""What a session's transcript holds the moment its turn ends (P7), on both machines."""
from concurrent.futures import ThreadPoolExecutor
from fork import *

rogue, ghost = places("end")
for f in ("at-stop.pl", "held-open.sh"):
    ghost.put(f"{ghost.root}/bin/{f}", open(f"{HERE}/{f}").read())
ghost.sh(f"chmod +x {ghost.root}/bin/*")


PROMPTS = " ".join(shlex.quote(f"Reply with two short sentences about {x}.") for x in os.environ.get("ABOUT", "rivers lakes").split())


def one(p):
    d = f"{p.root}/bin" if p.ssh else HERE
    r = p.sh(f"{d}/held-open.sh {p.cfg} {p.home}/work {p.root}/stop.log {PROMPTS}; cat {p.root}/stop.log {p.root}/stop.log.results", timeout=90)
    return f"== {p.name}\n{r.stdout}{r.stderr[-300:]}"


with ThreadPoolExecutor(2) as ex:
    print("\n".join(ex.map(one, (rogue, ghost))))
