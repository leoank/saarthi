#!/usr/bin/env bash
# EXP-20261225-cyez13 on x86_64: each candidate through the list on five images, the tailnet and the rate, in builds on a
# Linux builder. OUT is where the logs go (the run's folder, or a scratch one).
set -u
cd "$(dirname "$0")/../.." || exit 1
out=${YAJNA_RUN_DIR:-${OUT:-$(mktemp -d)}}
try() { # <candidate> <what>
  p=$(nix build --no-link --print-out-paths -f spikes/34-release/try.nix --argstr system x86_64-linux --argstr candidate "$1" --argstr what "$2") &&
    cat "$p" > "$out/x86_64-$1-$2.log" && grep RESULT "$out/x86_64-$1-$2.log"
}
for c in a b c d; do try $c list; done
for c in b c d; do try $c tailnet; done
for c in c d; do try $c rate; done
echo "$out"
