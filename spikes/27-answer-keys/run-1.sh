#!/usr/bin/env bash
# What claude's registry says while a question's answer is typed key by key (EXP-20261224-t30xka): run-1.sh <scratch dir>. Three turns on Haiku, a
# minute; it needs a node with a Claude account behind `saarthi run`.
set -euo pipefail
cd "$(dirname "$0")"; out=${1:?a scratch directory}; mkdir -p "$out"
python3 session.py answers "$out"
python3 look.py "$out"
