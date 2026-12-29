#!/usr/bin/env bash
# EXP-20261229-3jbtdk: run.sh claude|pi. macOS, as the agents are confined by `sandbox-exec`. CLAUDE names the program itself, and no wrapper of it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
python3 -u "$here/$1.py" 2>&1 | tee "$YAJNA_RUN_DIR/$1.log"
