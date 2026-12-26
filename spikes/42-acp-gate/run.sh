#!/usr/bin/env bash
# EXP-20261226-k665r3: run.sh gemini|codex
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
# Not under /tmp: Codex lets every session write there, so nothing in it is outside.
if [ "$1" = codex ]; then SPIKE_DIR=$(getconf DARWIN_USER_TEMP_DIR); export SPIKE_DIR; fi
python3 "$(dirname "$0")/gate.py" "$1" 2>&1 | tee "$YAJNA_RUN_DIR/$1.log"
