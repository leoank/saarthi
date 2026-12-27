#!/usr/bin/env bash
# EXP-20261227-b85b7e: which files have something run, and how long a walk takes. macOS with Claude Code installed; no account; four
# minutes. The folders to be walked are the arguments, and are only read.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out"
python3 "$here/whole.py" > "$out/whole.jsonl"
rustc -O -o "$TMPDIR/walk" "$here/walk.rs"
for threads in 1 4 8 16; do "$TMPDIR/walk" "$threads" "$@"; done | tee "$out/walk.txt"
