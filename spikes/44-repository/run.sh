#!/usr/bin/env bash
# EXP-20261226-pd5shb, all cases; about two minutes. macOS, with Claude Code installed. Uses no account.
set -euo pipefail
out=${YAJNA_RUN_DIR:-$(dirname "$0")/live}; mkdir -p "$out"
python3 "$(dirname "$0")/repo.py" | tee "$out/cases.jsonl"
