#!/usr/bin/env bash
# EXP-20261225-bey3n3, P1, P2 and P5: apart.patch on a clone of this repository, then the workspace's tests on a Linux
# builder and the two new ones here. DIR=<a scratch folder> f5.sh [linux|here]...
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; : "${DIR:?a scratch folder}"
rm -rf "$DIR/apart"; git clone -q "$here/../.." "$DIR/apart"; cd "$DIR/apart"
git apply "$here/apart.patch"
for what in ${@:-linux here}; do
  case $what in
  linux) nix build -L --no-link .#checks.x86_64-linux.workspace 2>&1 ;;
  here)
    system=$(nix eval --raw --impure --expr builtins.currentSystem)
    nix build -L --no-link --impure --expr "let f = builtins.getFlake \"git+file://$PWD\"; in f.checks.$system.workspace.overrideAttrs (o: {
      checkPhase = builtins.replaceStrings [ \"--workspace --no-fail-fast\" ] [ \"-p saarthi-hub --test lineage apart\" ] o.checkPhase; })" 2>&1 ;;
  esac | grep 'APART\|apart\|FAILED\|panicked\|test result' | sed "s/^saarthi-test> /$what: /"
done
