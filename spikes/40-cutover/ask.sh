#!/usr/bin/env bash
# ask.sh <system> <where to put it>: ask.rs built in place of the command line's main, in a clone of this repository, as that has all it needs.
set -euo pipefail
top=$(git rev-parse --show-toplevel); d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
git clone -q "$top" "$d/r"; cp "$(dirname "$0")/ask.rs" "$d/r/crates/cli/src/main.rs"
git -C "$d/r" -c user.name=ask -c user.email=ask@localhost commit -qam ask
cp "$(nix build "git+file://$d/r#packages.$1.saarthi" --no-link --print-out-paths)/bin/saarthi" "$2"
