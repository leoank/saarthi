#!/usr/bin/env bash
# EXP-20261229-26appq: which commands of Claude Code's switch the model, the effort or the permission mode. CLAUDE names the program itself.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 -u "$here/rights.py" "$@" 2>&1 | tee "$YAJNA_RUN_DIR/rights.log"
