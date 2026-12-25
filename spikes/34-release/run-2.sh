#!/usr/bin/env bash
# EXP-20261225-cyez13: what musl and glibc say of the main thread's stack (stack.c), and what Cedar makes of it in a
# program of candidate b's (cedar/main.rs).
set -u
cd "$(dirname "$0")/../.." || exit 1
out=${YAJNA_RUN_DIR:-${OUT:-$(mktemp -d)}}
for s in x86_64-linux aarch64-linux; do
  cat "$(nix build --no-link --print-out-paths -f spikes/34-release/stack.nix --argstr system $s)" | tee "$out/stack-$s.log"
done
cat "$(nix build --no-link --print-out-paths -f spikes/34-release/portable.nix --argstr system x86_64-linux b.cedar)" | tee "$out/cedar.log"
echo "$out"
