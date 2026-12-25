#!/usr/bin/env bash
# EXP-20261225-qemdsq, the pick again (402 and billing_error) and beside it what it is chosen over: refused to all at once, a
# background agent, claude's own requests, auto mode's judge, the retry watchdog, and three minutes with nothing sent.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${YAJNA_RUN_DIR:-$here/live}; mkdir -p "$out"; cases=$(mktemp -d)
python=$(nix build --no-link --print-out-paths --impure --expr '(builtins.getFlake (toString ./.)).inputs.nixpkgs.legacyPackages.${builtins.currentSystem}.python3.withPackages (p: [p.pyte])')/bin/python3
while read -r way place mode options; do echo "$way $place $mode $cases${options:+ $options}"; done <<'CASES' | xargs -P "${JOBS:-7}" -L 1 "$python" "$here/case.py" || echo "some case failed"
402sure first headless
402sure first terminal
402sure tool headless
402sure tool terminal
402sure agent headless
402sure agent terminal
402sure all headless helpers=1 quiet=180
402sure all terminal helpers=1 quiet=180
402sure late headless helpers=1 quiet=180
402sure late terminal helpers=1 quiet=180
402sure both headless quiet=180
402sure both headless bg=1 quiet=180
402sure both terminal quiet=180
402sure agent headless bg=1
402sure agent headless text=1
402sure agent terminal text=1
402sure helpers headless helpers=1 quiet=180
402sure helpers terminal helpers=1 quiet=180
402sure tool headless judge=1
402sure tool terminal judge=1
402sure first headless watch=1
402 first headless watch=1
429gateway first headless watch=1
400 first terminal quiet=1
403 tool terminal quiet=1
ssedone first headless
ssedone first terminal
ssedone tool headless
ssedone tool terminal
ssedone agent headless
ssedone agent terminal
CASES
"$python" "$here/table.py" "$cases" "$out"
rm -r "$cases"
