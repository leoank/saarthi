#!/usr/bin/env bash
# EXP-20261227-47majk, a further round, on Linux: linux.nix with trust.py, and what it wrote.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
cp "$(nix build -f "$(dirname "$0")/linux.nix" --argstr script trust.py --no-link --print-out-paths)"/out/* "$YAJNA_RUN_DIR/"
mv "$YAJNA_RUN_DIR/codex.log" "$YAJNA_RUN_DIR/trust.log"
tail -1 "$YAJNA_RUN_DIR/trust.log"
