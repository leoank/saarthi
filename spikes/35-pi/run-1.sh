#!/usr/bin/env bash
# EXP-20261225-eza01j, one part of it: run-1.sh rpc|sessions|terminal|more. Pi and the stand-in model alone; no network, no key.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 "$(dirname "$0")/$1.py" 2>&1 | tee "$YAJNA_RUN_DIR/$1.log"
