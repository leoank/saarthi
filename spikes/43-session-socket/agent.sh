#!/usr/bin/env bash
# EXP-20261226-ktshq6, P5 and P6: agent.sh mode|request|full <turns>. Uses an account of the hub's.
set -euo pipefail
out=${YAJNA_RUN_DIR:-$(dirname "$0")/live}; mkdir -p "$out"
python3 "$(dirname "$0")/agent.py" "$1" "$2" 2>&1 | tee "$out/$1.txt"
