#!/usr/bin/env bash
# EXP-20261227-47majk on Linux: linux.nix, and what it wrote.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
cp "$(nix build -f "$(dirname "$0")/linux.nix" --no-link --print-out-paths)"/out/* "$YAJNA_RUN_DIR/"
tail -1 "$YAJNA_RUN_DIR/codex.log"
