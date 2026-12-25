#!/usr/bin/env bash
# EXP-20261225-qemdsq: a suggestion refused, which claude asks for only once a session has had answers; for the pick, a 429 and a 529.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out"; cases=$(mktemp -d)
python=$(nix build --no-link --print-out-paths --impure --expr '(builtins.getFlake (toString ./.)).inputs.nixpkgs.legacyPackages.${builtins.currentSystem}.python3.withPackages (p: [p.pyte])')/bin/python3
while read -r way place mode options; do echo "$way $place $mode $cases${options:+ $options}"; done <<'CASES' | xargs -P "${JOBS:-7}" -L 1 "$python" "$here/case.py" || echo "some case failed"
402sure helpers headless helpers=1 warm=2 quiet=90
402sure helpers terminal helpers=1 warm=2 quiet=90
429 helpers headless helpers=1 warm=2 quiet=90
429 helpers terminal helpers=1 warm=2 quiet=90
529 helpers headless helpers=1 warm=2 quiet=90
529 helpers terminal helpers=1 warm=2 quiet=90
402sure all terminal helpers=1 warm=2 quiet=90
CASES
"$python" "$here/table.py" "$cases" "$out"
rm -r "$cases"
