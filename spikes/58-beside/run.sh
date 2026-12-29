#!/usr/bin/env bash
# EXP-20261229-7p3mmd: run.sh beside|menu|bare|final|opens|whole|slow|traps [run]. macOS, confined by `sandbox-exec`; `menu`, `opens` and `whole` need tmux, and `whole` our own programs in BIN. CLAUDE names the program itself.
set -euo pipefail
cd "$(dirname "$0")"
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 -u "$1.py" "${@:2}" 2>&1 | tee "$YAJNA_RUN_DIR/$1.log"
