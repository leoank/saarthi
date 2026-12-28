#!/usr/bin/env bash
# EXP-20261228-058fy4: Pi with a server of one's own that it does not know, under an account of the hub's. macOS, as the agents are confined by `sandbox-exec`.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
mkdir -p "$YAJNA_RUN_DIR"
python3 "$(dirname "$0")/try.py" 2>&1 | tee "$YAJNA_RUN_DIR/try.log"
