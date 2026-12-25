#!/bin/sh
# EXP-20261225-8eskt4, run 5: a fork made at a terminal of a session with an agent, five turns of haiku.
# OUT=<an empty scratch directory>
cd "$(dirname "$0")" && python3 forked.py "$OUT"
