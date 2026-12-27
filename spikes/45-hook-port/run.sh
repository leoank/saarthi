#!/usr/bin/env bash
# EXP-20261226-sazn08 on macOS, with Claude Code installed: a stranger at the hook port of a node of its own, who is at the other end of
# a connection, and what Claude Code's hook sends. No account; under a minute once it is built.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out"
cargo test -p saarthi-hub --test hook_port -- --nocapture 2>/dev/null | grep ': ' | tee "$out/stranger.txt"
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
/usr/bin/cc -o "$t/peer" "$here/peer.c"
# How many of each user's there are, and to where, is nobody's to know.
"$t/peer" | sed "s/^other.* \(uid .*\)/another user's: \1/" | sort | uniq -c | tee "$out/peer.txt"
python3 "$here/headers.py" | tee "$out/headers.jsonl"
