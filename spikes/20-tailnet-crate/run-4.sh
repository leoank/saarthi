#!/usr/bin/env bash
# What needs a real tailnet: hub/tests/tailnet.rs on sandhi's crate and libtailscale with a key
# of the owner's, reusable, ephemeral and pre-approved, in the file it is given.
#   OUT=<scratch directory> SAARTHI_TAILNET_AUTHKEY_FILE=<file> spikes/20-tailnet-crate/run-4.sh
# In the dev shell, from the root. The key goes nowhere but to tsnet.
set -euo pipefail
here=$PWD/spikes/20-tailnet-crate; out=${OUT:?a scratch directory}; mkdir -p "$out"; out=$(cd "$out" && pwd)
: "${SAARTHI_TAILNET_AUTHKEY_FILE:?a file with an auth key}"
[ -d "$out/tree/saarthi" ] || "$here/tree.sh" "$out/tree"
LIBTAILSCALE_LIB_DIR=$(nix build --no-link --print-out-paths "path:$out/tree/sandhi#libtailscale")/lib
export LIBTAILSCALE_LIB_DIR CARGO_TARGET_DIR=$out/target
cd "$out/tree/saarthi"
cargo test --offline -p saarthi-hub --test tailnet a_node_links 2>&1 | grep -E '^test |panicked|^skipped|^error'
