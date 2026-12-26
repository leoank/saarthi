#!/usr/bin/env bash
# EXP-20261226-rxf7fd: Pi under an account of each of three providers, through a relay. macOS, as the agents are confined by `sandbox-exec`.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
mkdir -p "$YAJNA_RUN_DIR"
python3 "$(dirname "$0")/try.py" 2>&1 | tee "$YAJNA_RUN_DIR/try.log"
