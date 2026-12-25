#!/usr/bin/env bash
# On the hub's machine: run-1.sh <directory of hub.db>, beside a build of this crate. Everything at nice 19; only counts, sizes
# and times are printed. hub.db is not opened by the hub's code, which would turn it to WAL: its copy v1.db is.
set -euo pipefail
b=$(cd "$(dirname "$0")" && pwd)/target/release/migrate-v1; cd "$1"
run() { echo "\$ $*"; nice -n 19 "$b" "$@"; }
cold() { dd of="$1" oflag=nocache conv=notrunc,fdatasync count=0 status=none; }  # drops the file from the page cache
rm -f v1.db*; cp hub.db v1.db
for _ in 1 2; do cold v1.db; echo "== cold"; run migrate v1.db v2.db 3 7 keep; done
echo "== warm"; run migrate v1.db v2.db 3 7 keep
echo "== warm, one reader"; run migrate v1.db v2.db 1 7 keep
run compare v1.db v2.db; run carried v1.db v2.db
echo "== all of the health"; run migrate v1.db v2.db 3 100000 keep
echo "== without the bodies of PreToolUse and PostToolUse"; run migrate v1.db v2.db 3 7 drop
echo "== thinned: every session that ended over 14 days before the last"
cp v1.db thin.db; run prune thin.db 14; run migrate thin.db thin2.db 3 7 keep
run carried v1.db thin2.db; run compare thin.db thin2.db
rm -f v2.db thin.db thin2.db thin.db-* v1.db-*
