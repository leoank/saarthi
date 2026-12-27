#!/usr/bin/env bash
# EXP-20261226-phcx0z, 5, and EXP-20261227-5gr038: the installed Claude Code by a real node, on the host and in this machine's sandbox,
# in a folder that is not trusted and in one that is. No account.
set -euo pipefail
out=${YAJNA_RUN_DIR:-$PWD/live}; mkdir -p "$out"
SAARTHI_REAL_CLAUDE=${SAARTHI_REAL_CLAUDE:-$(sed -n 's/.*exec \(\/nix\/store\/[^ ]*\/bin\/claude\).*/\1/p' "$(command -v claude)")}
export SAARTHI_REAL_CLAUDE
cargo test -p saarthi-hub --test real_repository -- --ignored --nocapture 2>/dev/null | grep '^{"' | tee "$out/box.jsonl"
