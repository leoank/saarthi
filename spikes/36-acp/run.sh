#!/usr/bin/env bash
# EXP-20261225-fbbhdp: run.sh gemini|codex. The agent and the stand-in model of spikes/35-pi alone; no network, no login.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 "$(dirname "$0")/turns.py" "$1" 2>&1 | tee "$YAJNA_RUN_DIR/$1.log"
