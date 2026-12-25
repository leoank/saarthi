#!/usr/bin/env bash
# EXP-20261225-fwr5vj, in the dev shell: `run.sh` with the stand-in for claude, `run.sh --real` with claude under the deployed
# `saarthi run` (haiku, four turns). OUT is where the lines go.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$here/target}
cargo build -q --manifest-path "$here/Cargo.toml"
dir=$(mktemp -d /tmp/aw37.XXXX) # a socket's path has 104 bytes
trap 'rm -rf "$dir"' EXIT
out=${OUT:-${YAJNA_RUN_DIR:-$dir}/out.log}
go="$CARGO_TARGET_DIR/debug/away"
if [ "${1:-}" = --real ]; then
  # Not as the child of whatever session this is started from.
  env -i HOME="$HOME" USER="$USER" PATH="$PATH" TERM=xterm-256color LANG=C.UTF-8 saarthi run --command "$go" -- "$dir" --real </dev/null | tr -d '\r' >"$out"
else
  "$go" "$dir" >"$out"
fi
cat "$out"
