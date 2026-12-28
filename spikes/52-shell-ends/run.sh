#!/usr/bin/env bash
# EXP-20261228-39sbs7: what Claude Code says of the end of a shell in the background. macOS, confined; CLAUDE names the program. No account, no other host.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
mkdir -p "$YAJNA_RUN_DIR"
python3 "$(dirname "$0")/try.py" 2>&1 | tee "$YAJNA_RUN_DIR/try.log"
