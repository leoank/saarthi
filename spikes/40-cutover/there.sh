#!/usr/bin/env bash
# On the hub's machine: there.sh <directory with the copy as hub.db> <today's saarthi-hub> <a python3>. The guide's move, on a copy of the copy, with
# nothing of it in the page cache and then warm. Counts, sizes and times only. Leaves x1/v1/hub.db and x1/hub.db.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); cd "$1"; hub=$2; py=$3
run() { "$py" -I "$here/timed.py" "$@"; }
cold() { sync "$1"; dd of="$1" oflag=nocache conv=notrunc,fdatasync count=0 status=none; }
size() { stat -c '%n %s' "$@"; df -h . | awk 'NR==2{print "free " $4}'; }
sha256sum hub.db | cut -c1-16
rm -rf x1; mkdir x1; cp hub.db x1/hub.db; cd x1
# As the live file is, which the copy's making turned off.
"$py" -I -c 'import sqlite3; c = sqlite3.connect("hub.db"); print("journal:", *c.execute("PRAGMA journal_mode = WAL").fetchone())'
sha256sum hub.db | cut -c1-16
# The guide, from here on.
mkdir v1 && mv hub.db* v1/
cold v1/hub.db; echo "== nothing read before"; run "$hub" migrate-v1 v1/hub.db hub.db; size v1/hub.db hub.db; rm hub.db*
echo "== the old file read first"; run cat v1/hub.db > /dev/null; run "$hub" migrate-v1 v1/hub.db hub.db; size v1/hub.db hub.db*
sha256sum v1/hub.db | cut -c1-16
