#!/usr/bin/env bash
# On the hub's machine: run.sh <directory of hub.db>, in the dev shell, this tree with the one of 2743e3e at was/OLD. At
# nice 19; only counts, kinds, sizes and times are printed. hub.db is copied, never opened.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); top=$here/../..; export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=$top/target
build() { nice -n 19 cargo build --release --quiet "$@"; }
build --manifest-path "$top/Cargo.toml" -p saarthi-hub; build --manifest-path "$here/Cargo.toml"
CARGO_TARGET_DIR=$here/was/target build --manifest-path "$here/was/Cargo.toml"
hub=$top/target/release/saarthi-hub; b=$top/target/release/moved-again; was=$here/was/target/release/was; cd "$1"
run() { echo "\$ ${*##*/}"; s=$(date +%s%N); nice -n 19 "$@"; echo "took $((($(date +%s%N) - s) / 1000000)) ms"; }
size() { stat -c '%n %s' "$@"; }
rm -f v1.db* v2.db* thin*.db* was.txt; sha256sum hub.db | cut -c1-16; cp hub.db v1.db
nice -n 19 "$was" v1.db > was.txt
run "$hub" migrate-v1 v1.db v2.db; size v1.db v2.db
echo "== compared"; run "$b" compare v1.db v2.db was.txt
echo "== read again"; run "$hub" reindex v2.db; run "$hub" set-aside v2.db
echo "== thinned, every session that ended over 14 days before the last"
cp v1.db thin.db; run "$b" thin thin.db 14; nice -n 19 "$was" thin.db > was.txt
run "$hub" migrate-v1 thin.db thin2.db; run "$b" compare thin.db thin2.db was.txt
sha256sum hub.db | cut -c1-16
rm -f v2.db* thin*.db* v1.db* was.txt
