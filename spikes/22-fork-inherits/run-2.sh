#!/usr/bin/env bash
# On the hub's machine, beside the copy take-copy.sh made: run-2.sh <directory of hub.db>. Only counts, sizes and times are printed.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); cd "$1"; py=$(nix build --no-link --print-out-paths nixpkgs#python3)/bin/python3
for w in sizes forks differ cases; do echo "== $w"; nice -n 19 "$py" -I "$here/inherit.py" $w hub.db work.db; done
rm -f work.db
