#!/usr/bin/env bash
# P8: the time and peak memory of today's rebuild and moves on a 50 MB transcript, and of the
# same work line by line. run-6.sh <a short real transcript>; three passes each, here and on ghost001.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
here=spikes/19-fork; out=${OUT:-$here/live}/big; mkdir -p "$out"
{
  echo '// cut out of crates/node by run-6.sh'
  printf 'use std::collections::HashSet;\nuse serde_json::Value;\n\n'
  git show HEAD:crates/node/src/transcript.rs | sed -n '/^pub fn rebuild/,/^}/p'
  git show HEAD:crates/node/src/fork.rs | sed -n '/^pub fn moves/,/^}/p;/^pub fn rewrite/,/^}/p'
} >$here/measure/src/today.rs
python3 $here/big.py "$1" 50 "$out/source.jsonl" >"$out/cwd"
cwd=$(cat "$out/cwd"); home=${cwd%/src/*}
pass() { for mode in today stream; do for _ in 1 2 3; do "$1" $mode "$2/source.jsonl" "$2/out.jsonl" "$cwd" "$home"; done; done; }
(cd $here/measure && cargo build --release -q)
echo "== rogue"; pass $here/measure/target/release/measure "$out"
there=exp-a2-scratch/big; ssh ghost001 "mkdir -p $there/measure"
tar -C $here/measure --exclude target -cf - . | ssh ghost001 "tar -C $there/measure -xf -"
gzip -c "$out/source.jsonl" | ssh ghost001 "gunzip > $there/source.jsonl"
echo "== ghost001"
{ echo "cwd='$cwd'; home='$home'"; declare -f pass
  echo "cd $there/measure && nix shell nixpkgs#cargo nixpkgs#rustc nixpkgs#gcc -c cargo build --release -q && cd .. && pass measure/target/release/measure ."; } | ssh ghost001 bash
