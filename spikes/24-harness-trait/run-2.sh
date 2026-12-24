#!/usr/bin/env bash
# What the spike's harness makes of what was recorded: run-2.sh <scratch dir of run-1.sh> [transcripts, else ~/.claude/projects].
# The turns of RUN-20261224-j8mwnp, the core's items over every transcript here, and a restore line by line. Prints counts, no text.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); top=$(git -C "$here" rev-parse --show-toplevel); d=$1
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=$d/target ARRIVALS=$d/arrivals TRANSCRIPTS=${2:-$HOME/.claude/projects}
mkdir -p "$ARRIVALS"; tar xzf "$top/notes/runs/RUN-20261224-j8mwnp/arrivals.tgz" -C "$ARRIVALS"
cd "$d/repo"
run() { echo "== $2"; cargo test -q -p "$1" --test "$2" -- --ignored --nocapture ${3:-} 2>&1 | grep -vE '^$|warning|running'; }
run saarthi-harness arrivals
run saarthi-core facts
run saarthi-harness restore pushed
bin=$(cargo test -p saarthi-harness --test restore --no-run --message-format=json 2>/dev/null |
  python3 -c 'import json,sys; print([m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable")][-1])')
echo "== the largest"; /usr/bin/time -l "$bin" --ignored --nocapture largest 2>&1 | grep -E 'MB|maximum resident'
