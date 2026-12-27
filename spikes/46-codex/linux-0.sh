#!/usr/bin/env bash
# EXP-20261227-47majk where the kernel lets one program of a user read another's memory: the logins alone.
set -euo pipefail
export YAJNA_RUN_DIR="${YAJNA_RUN_DIR:-$(mktemp -d)}"
cp "$(nix build -f "$(dirname "$0")/linux.nix" --arg scope 0 --argstr sections e --no-link --print-out-paths)"/out/codex.log "$YAJNA_RUN_DIR/"
tail -1 "$YAJNA_RUN_DIR/codex.log"
