#!/usr/bin/env bash
# EXP-20261225-cyez13 on aarch64: candidates c and d in a virtual machine of our own (vm.nix), on a Mac with Apple silicon.
set -u
cd "$(dirname "$0")/../.." || exit 1
out=${YAJNA_RUN_DIR:-${OUT:-$(mktemp -d)}}
scratch=$(mktemp -d)
vm=$(nix build --impure --no-link --print-out-paths -f spikes/34-release/vm.nix --argstr out "$scratch") || exit 1
(cd "$scratch" && "$vm/bin/run-try34-vm" < /dev/null) | grep -a '^try: ' | sed 's/^try: //' | tr -d '\r' | tee "$out/aarch64.log" | grep 'RESULT\|=='
rm -rf "$scratch"
echo "$out"
