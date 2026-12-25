#!/usr/bin/env bash
# On the hub's machine: run-1.sh <directory of hub.db>, beside release builds of the hub and of this crate. At nice 19; only
# counts, kinds, sizes and times are printed. hub.db is copied, never opened.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); hub=$here/../../target/release/saarthi-hub; b=$here/target/release/migrated; cd "$1"
run() { echo "\$ ${*##*/}"; s=$(date +%s%N); nice -n 19 "$@"; echo "took $((($(date +%s%N) - s) / 1000000)) ms"; }
cold() { dd of="$1" oflag=nocache conv=notrunc,fdatasync count=0 status=none; }  # drops the file from the page cache
size() { stat -c '%n %s' "$@"; }
rm -f v1.db* v2.db* thin*.db*; sha256sum hub.db | cut -c1-16; cp hub.db v1.db
cold v1.db; echo "== cold"; run "$hub" migrate-v1 v1.db v2.db; size v1.db v2.db; rm v2.db
echo "== warm"; run "$hub" migrate-v1 v1.db v2.db
sha256sum v1.db | cut -c1-16
echo "== compared"; run "$b" compare v1.db v2.db
echo "== read again"; run "$hub" reindex v2.db
echo "== compared after that"; run "$b" compare v1.db v2.db | sed -n '/^== differ/,$p' | sha256sum
echo "== thinned, every session that ended over 14 days before the last"
cp v1.db thin.db; run "$b" thin thin.db 14; run "$hub" migrate-v1 thin.db thin2.db; run "$b" compare thin.db thin2.db
rm -f v2.db* thin*.db* v1.db*
echo "== the disk"; run "$b" disk . 2000
sha256sum hub.db | cut -c1-16
