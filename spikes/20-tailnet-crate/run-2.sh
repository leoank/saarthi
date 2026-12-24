#!/usr/bin/env bash
# An identity expired, then one deleted, at a headscale of our own while it runs; its state each
# half second, and what a new start on its state with the key does.
#   OUT=<run-1's scratch directory> spikes/20-tailnet-crate/run-2.sh  (in the dev shell, from the root)
set -uo pipefail
here=$PWD/spikes/20-tailnet-crate; out=$(cd "${OUT:?}" && pwd)
export CARGO_TARGET_DIR=$out/target HS_PORT=18480
LIBTAILSCALE_LIB_DIR=$(nix build --no-link --print-out-paths "path:$out/tree/sandhi#libtailscale")/lib
export LIBTAILSCALE_LIB_DIR
rm -rf "$out/logout"; cp -R "$here/logout" "$out/logout"
cat > "$out/logout/Cargo.toml" <<T
[package]
name = "logout"
version = "0.0.0"
edition = "2024"
[dependencies]
anyhow = "1"
serde_json = "1"
tokio = { version = "1", features = ["full"] }
sandhi-tailnet = { path = "$out/tree/saarthi/crates/sandhi-tailnet" }
[workspace]
T
cp Cargo.lock "$out/logout/"
(cd "$out/logout" && cargo build --offline) 2>&1 | grep -E '^error' -A9
for how in expire delete; do
  echo "== $how"
  rm -rf "$out/identity"
  "$here/with-headscale.sh" "$out/headscale-$how" "$out/target/debug/logout" "$out/identity" $how 2>&1 | grep -v '^20[0-9][0-9]/'
done
