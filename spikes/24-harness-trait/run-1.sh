#!/usr/bin/env bash
# The spike of EXP-20261224-mey4tg against the suites: run-1.sh <scratch dir>. A clone of this repository at the commit the
# patch is made on, its whole suite, then the harness crate and the patch, clippy, the whole suite again, and whether a test
# was touched. Its own target directory, about 6 GB; five minutes built from nothing.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); top=$(git -C "$here" rev-parse --show-toplevel); d=$1
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=$d/target
mkdir -p "$d"; rm -rf "$d/repo"; git clone -q "$top" "$d/repo"; cd "$d/repo"
git checkout -q --detach 67647f5c916b03a94274142ab9e7b4e92f8b0855
suite() {
  local code=0; cargo test --workspace --no-fail-fast >"$d/$1.log" 2>&1 || code=$?
  awk -v n="$1" -v code=$code '/^test result/ {p += $4; f += $6; i += $8} END {print n ": " p " passed, " f " failed, " i " ignored; cargo exits " code}' "$d/$1.log"
  grep -E 'FAILED|panicked' "$d/$1.log" || true
}
suite baseline
cp -R "$here/harness" crates/harness; git apply "$here/node.patch"
cargo fmt --check && echo "fmt: clean"
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | grep -E '^(error|warning: unused)|could not compile' || echo "clippy: clean"
suite spike
python3 "$here/untouched.py" "$d/baseline.log" "$d/spike.log"
for rev in HEAD WORK; do
  ([ $rev = HEAD ] && git show HEAD:crates/node/src/link.rs || cat crates/node/src/link.rs) |
    awk -v r=$rev '/^async fn act\(/ {s = NR} s && /^}/ {print "link::act, " r ": " NR - s + 1 " lines"; exit}'
done
