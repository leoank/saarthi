#!/usr/bin/env bash
# EXP-20261226-phcx0z: all of it but the sandbox (box.sh), about ten minutes. macOS, Claude Code installed, a build of saarthi in target/debug;
# BINS names another place for that build; NODE the saarthi-node of a release for the last case. Uses no account.
set -euo pipefail
out=${YAJNA_RUN_DIR:-$PWD/live}; mkdir -p "$out"; out=$(cd "$out" && pwd)
node=$(command -v "${NODE:-saarthi-node}")
cd "$(dirname "$0")"
for part in read trust address hub hooks changes more by_file; do python3 hold.py $part 2>/dev/null >"$out/$part.jsonl"; done
python3 joined.py 2>/dev/null >"$out/joined.jsonl"
python3 term.py 2>/dev/null >"$out/terminal.jsonl"
for n in "$node" "${BINS:-../../target/debug}/saarthi-node"; do python3 node.py "$n" 2>/dev/null; done >"$out/node.jsonl"
