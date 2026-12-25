#!/usr/bin/env bash
# A copy of this repository at HEAD in <scratch>, standing on sandhi's tailnet crate:
#   tree.sh <scratch> [<sandhi's checkout>]
# <scratch>/saarthi has sandhi's crate as crates/sandhi-tailnet, unchanged but for what
# android.patch adds, and thin.rs in place of crates/tailnet. <scratch>/sandhi is sandhi at the commit
# read here, whose flake builds libtailscale. sandhi's checkout is only read.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(git -C "$here" rev-parse --show-toplevel)
to=$1; sandhi=${2:-$root/../../sandhi/main}; rev=b307505
mkdir -p "$to/saarthi" "$to/sandhi"
git -C "$root" archive HEAD | tar -x -C "$to/saarthi"
git -C "$sandhi" archive "$rev" flake.nix flake.lock nix crates Cargo.toml Cargo.lock | tar -x -C "$to/sandhi"
cd "$to/saarthi"
rm -rf crates/sandhi-tailnet; cp -R "$to/sandhi/crates/tailnet" crates/sandhi-tailnet
[ -z "${ANDROID:-}" ] || patch -s -p1 -d crates/sandhi-tailnet < "$here/android.patch"
rm crates/tailnet/build.rs crates/tailnet/src/ffi.rs
cp "$here/thin.rs" crates/tailnet/src/lib.rs
cat > crates/tailnet/Cargo.toml <<'T'
[package]
name = "saarthi-tailnet"
version.workspace = true
edition.workspace = true
publish = false

[dependencies]
sandhi-tailnet = { path = "../sandhi-tailnet" }
hyper-util = { version = "0.1.21", features = ["tokio"] }
tokio = { version = "1.53.3", features = ["net"] }
tokio-stream = "0.1.19"
tonic = "0.14.6"
tower = { version = "0.5.3", features = ["util"] }
T
perl -pi -e 's{"crates/tailnet"}{"crates/tailnet", "crates/sandhi-tailnet"}' Cargo.toml
# Where saarthi's own code changes: the two calls that are tonic's, and a field more in Options.
perl -pi -e 's/tailnet\.connector\(\)/saarthi_tailnet::connector(&tailnet)/' crates/node/src/link.rs crates/core/src/tailnet.rs
perl -pi -e 's/tailnet\.incoming\(port\)/saarthi_tailnet::incoming(tailnet, port)/' crates/hub/src/lib.rs
perl -0pi -e 's/( *)(give_up_after: [^\n]*,\n)/$1$2$1stall_after: None,\n/g' \
  crates/hub/src/main.rs crates/hub/tests/tailnet.rs crates/node/src/node.rs crates/cli/src/agent.rs crates/core/src/tailnet.rs
