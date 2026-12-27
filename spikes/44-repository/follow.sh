#!/usr/bin/env bash
# EXP-20261227-5gr038: what of a repository runs and is read as today and with its person's settings alone. macOS with Claude Code
# installed; no account; under a minute.
set -euo pipefail
out=${YAJNA_RUN_DIR:-$(dirname "$0")/live}; mkdir -p "$out"
python3 "$(dirname "$0")/follow.py" | tee "$out/follow.jsonl"
