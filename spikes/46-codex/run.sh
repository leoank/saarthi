#!/usr/bin/env bash
# EXP-20261227-47majk: run.sh [a b d e]. Codex's app-server and the stand-in model of spikes/35-pi alone, in a sandbox of ours; no login.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 "$(dirname "$0")/app.py" "$@" 2>&1 | tee "$YAJNA_RUN_DIR/codex.log"
