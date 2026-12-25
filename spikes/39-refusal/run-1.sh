#!/usr/bin/env bash
# EXP-20261225-qemdsq: every way of refusing (WAYS) in every place (PLACES), headless and at a terminal, JOBS at a time.
# Writes cases.jsonl, a line for each, and table.txt. About a quarter of an hour, as some ways are tried again for minutes.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out"; cases=$(mktemp -d)
python=$(nix build --no-link --print-out-paths --impure --expr '(builtins.getFlake (toString ./.)).inputs.nixpkgs.legacyPackages.${builtins.currentSystem}.python3.withPackages (p: [p.pyte])')/bin/python3
for way in ${WAYS:-400 401 402 403 403plain 429 429after5 429after3600 429unified 429no 429billing 429gateway 529 529no sse0 sse ssebilling}; do
  for place in ${PLACES:-first tool agent}; do
    for mode in ${MODES:-headless terminal}; do echo "$way $place $mode $cases${OPTIONS:+ $OPTIONS}"; done
  done
done | xargs -P "${JOBS:-7}" -L 1 "$python" "$here/case.py" || echo "some case failed"
"$python" "$here/table.py" "$cases" "$out"
rm -r "$cases"
