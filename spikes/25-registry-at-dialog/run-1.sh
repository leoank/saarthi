#!/usr/bin/env bash
# What claude's registry says while a dialog waits (EXP-20261224-n6p7bs): run-1.sh <scratch dir>. Three sessions at once, 14 turns on
# Haiku, about two minutes; it needs a node with a Claude account behind `saarthi run`.
set -euo pipefail
cd "$(dirname "$0")"; out=$1; mkdir -p "$out"
for kind in unheld held letgo; do python3 session.py $kind "$out" & done; wait
python3 look.py "$out"
