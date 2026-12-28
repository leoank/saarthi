#!/usr/bin/env bash
# EXP-20261228-2d5kb5: a way to change the mode of a running session of Pi. macOS, as the agents are confined by `sandbox-exec`.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
mkdir -p "$YAJNA_RUN_DIR"
python3 "$(dirname "$0")/try.py" 2>&1 | tee "$YAJNA_RUN_DIR/try.log"
