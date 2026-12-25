#!/usr/bin/env bash
# What the node's keys do at a dialog (EXP-20261224-rb1yjt): run-1.sh <scratch dir>. Two sessions at once, about 14 turns on Haiku,
# two minutes; it needs a node with a Claude account behind `saarthi run`.
set -euo pipefail
cd "$(dirname "$0")"; out=${1:?a scratch directory}; mkdir -p "$out"
for kind in prompts others; do python3 session.py $kind "$out" & done; wait
python3 look.py "$out"
