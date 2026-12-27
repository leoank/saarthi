#!/usr/bin/env bash
# EXP-20261227-47majk, a further round: trust.py, in a sandbox of ours.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 "$(dirname "$0")/trust.py" 2>&1 | tee "$YAJNA_RUN_DIR/trust.log"
