#!/bin/sh
# EXP-20261225-8eskt4, run 2: the sessions with agents, one as a node drives it and one at a terminal, 24 turns of haiku with
# the agents' own, about five minutes; then each one's hooks, stream and registry in order. OUT=<an empty scratch directory>
cd "$(dirname "$0")" && python3 session.py "$OUT" && python3 terminal.py "$OUT" && for s in a a-resumed a-forked w; do echo "== $s"; python3 order.py "$OUT/$s"; done
