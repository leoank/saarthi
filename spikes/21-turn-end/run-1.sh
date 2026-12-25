#!/usr/bin/env bash
# The turns of EXP-20261224-j0e9jr: two scripts in each kind of session, then a turn the API refuses
# (a model that does not exist) in each; four sessions at a time: about 105 turns, three minutes. run-1.sh <scratch dir>
set -euo pipefail
cd "$(dirname "$0")"; out=$1; mkdir -p "$out"
printf '%s\n' "hand a" "wrapped a" "spawned a" "spawned b" "hand b" "wrapped b" "hand c" "spawned c" "hand error" "wrapped error" "spawned error" |
  xargs -P 4 -L 1 sh -c 'if [ "$1" = error ]; then export MODEL=claude-haiku-0; fi; python3 session.py "$0" "$1" "'"$out"'"'
python3 rules.py "$out"
