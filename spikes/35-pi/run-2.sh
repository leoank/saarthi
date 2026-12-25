#!/usr/bin/env bash
# EXP-20261225-eza3h0: Pi through a proxy made as the node's. Builds `box` of spikes/33-confinement.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 "$(dirname "$0")/routes.py" 2>&1 | tee "$YAJNA_RUN_DIR/routes.log"
