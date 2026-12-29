#!/usr/bin/env bash
# EXP-20261229-3jbtdk: Claude Code's own commands that crates/harness/src/claude/own.rs does not know. CLAUDE names the program itself.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}" BROWSER=/usr/bin/false
python3 -u "$here/own.py" 2>&1 | tee "$YAJNA_RUN_DIR/own.log"
