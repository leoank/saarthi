#!/usr/bin/env bash
# EXP-20261226-7e2y5h: a request that gets no byte for four minutes and then its answer, and one that gets none at all.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out"; cases=$(mktemp -d)
python=$(nix build --no-link --print-out-paths --impure --expr '(builtins.getFlake (toString ./.)).inputs.nixpkgs.legacyPackages.${builtins.currentSystem}.python3.withPackages (p: [p.pyte])')/bin/python3
for case in "held240 first headless" "held240 first terminal" "held3000 first headless" "held3000 first terminal"; do echo "$case $cases"; done |
  xargs -P 4 -L 1 "$python" "$here/case.py" || echo "some case failed"
"$python" "$here/table.py" "$cases" "$out"
rm -r "$cases"
