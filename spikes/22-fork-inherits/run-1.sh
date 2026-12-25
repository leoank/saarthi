#!/usr/bin/env bash
# The cases on a made database: run-1.sh <scratch dir>. On the live hub's copy: inherit.py sizes|forks|cases.
set -euo pipefail
cd "$(dirname "$0")"; d=$(mktemp -d "$1/made.XXXXXX")
TURNS=${TURNS:-1000} python3 made.py "$d/v1.db"
for w in forks cases; do echo "== $w"; python3 inherit.py $w "$d/v1.db" "$d/v2.db"; done
