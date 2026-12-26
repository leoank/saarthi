#!/usr/bin/env bash
# build.sh <folder>: puts what rehearse.py and size.py take into it, from the root of the repo in its dev shell: 0.30.1 and 0.30.0 as they
# were released, this commit's programs, and of both a hub that sends to a stand-in for the Claude API. A shared clone of 0.30.1 is
# made in the folder and removed.
set -euo pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd) here=$(pwd) old=3ad85e4c60b56013f3df2609145181ed8e0844d6
at() { nix build --no-link --print-out-paths "git+file://$here?rev=$(git rev-parse "$1")#$2" | head -1; }
{
  echo "V300=$(at v0.30.0 saarthi)/bin"; echo "OLD=$(at $old saarthi)/bin"; echo "OLD_HUB=$(at $old saarthi-hub)/bin/saarthi-hub"
  echo "NEW_HUB=$(nix build --no-link --print-out-paths .#saarthi-hub)/bin/saarthi-hub"
  echo "GRPC=$(nix build --inputs-from . --no-link --print-out-paths nixpkgs#grpcurl | head -1)/bin/grpcurl"
  echo "NEW=$out HUB30=$out/hub30 HUB31=$out/hub31"
} > "$out/env"
hub() { # <checkout> <name>
  cp "$here/spikes/44-to-0.31/hub.rs" "$1/crates/hub/tests/zz_rehearse.rs"
  built=$(cd "$1" && nix develop -c cargo test -p saarthi-hub --test zz_rehearse --no-run 2>&1 | grep -o 'target/debug/deps/zz_rehearse-[0-9a-f]*')
  cp "$1/$built" "$out/$2"; rm "$1/crates/hub/tests/zz_rehearse.rs"
}
hub "$here" hub31
cargo build -p saarthi -p saarthi-node --bins && cp target/debug/saarthi target/debug/saarthi-node "$out/"
git clone -q --shared --no-checkout "$here" "$out/src" && git -C "$out/src" checkout -q --detach $old
hub "$out/src" hub30
rm -rf "$out/src"
