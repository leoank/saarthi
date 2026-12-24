#!/usr/bin/env bash
# Two arms of one test, hub/tests/tailnet.rs, each against a headscale of its own on loopback:
# saarthi as it is, then saarthi on sandhi's crate and libtailscale; three times each. Then, on
# sandhi's, clippy, the whole suite, and the node with none of its features.
#   OUT=<scratch directory> spikes/20-tailnet-crate/run-1.sh      (in the dev shell, from the root)
set -uo pipefail
here=$PWD/spikes/20-tailnet-crate; out=${OUT:?a scratch directory}; mkdir -p "$out"; out=$(cd "$out" && pwd)
[ -d "$out/tree/saarthi" ] || "$here/tree.sh" "$out/tree"
theirs=$(nix build --no-link --print-out-paths "path:$out/tree/sandhi#libtailscale")/lib
join() { # <arm> <directory>
  for n in 1 2 3; do
    "$here/with-headscale.sh" "$out/headscale-$1" bash -c "cd $2 && cargo test --offline -p saarthi-hub --test tailnet" 2>&1 |
      grep -E '^test |panicked|^skipped' | sed "s/^/$1 $n: /"
  done
}
echo "== a node links to the hub over a tailnet"
join own "$PWD"
export LIBTAILSCALE_LIB_DIR=$theirs CARGO_TARGET_DIR=$out/target
join sandhi "$out/tree/saarthi"
cd "$out/tree/saarthi"
echo "== on sandhi's: clippy, the suite, the embedded node"
cargo clippy --offline --workspace --all-targets -- -D warnings 2>&1 | grep -E '^error|Finished'
cargo test --offline --workspace --no-fail-fast 2>&1 | grep -aE '^test .*FAILED|^test result' |
  awk '/FAILED/ && !/^test result/ {print} /^test result/ {p+=$4; f+=$6; i+=$8} END {print p " passed, " f " failed, " i " ignored"}'
env -u LIBTAILSCALE_LIB_DIR -u LIBGHOSTTY_VT cargo test --offline -p saarthi-node --no-default-features 2>&1 |
  awk '/^error/ {print} /^test result/ {p+=$4; f+=$6} END {print "embedded: " p " passed, " f " failed"}'
