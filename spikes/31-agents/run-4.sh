#!/bin/sh
# EXP-20261225-8eskt4, run 4: a prompt over the messaging socket while claude works and after, at most four turns of haiku.
# OUT=<an empty scratch directory>
cd "$(dirname "$0")" && python3 mail.py "$OUT"
