#!/usr/bin/env bash
# EXP-20261228-0230a4, all cases, and again for Claude Code with --include-partial-messages; about ten minutes, and fifteen more with
# --long for what each does by itself in the end. macOS, for confine.sb. No account. CLAUDE, PI and CODEX name the programs.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out/partial" "$out/long"
YAJNA_RUN_DIR=$out python3 "$here/quiet.py" > "$out/cases.txt"
PARTIAL=1 YAJNA_RUN_DIR=$out/partial python3 "$here/quiet.py" claude > "$out/partial.txt"
if [ "${1:-}" = --long ]; then
  YAJNA_RUN_DIR=$out/long python3 "$here/quiet.py" --long --only silent "silent after its first words" > "$out/long.txt"
fi
rm -f "$out"/*.jsonl "$out"/*.json "$out"/partial/* "$out"/long/*; rmdir "$out/partial" "$out/long"
