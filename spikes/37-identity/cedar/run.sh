#!/usr/bin/env bash
# EXP-20261225-fwr6fy, in the dev shell.
set -euo pipefail
cd "$(dirname "$0")"
CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target} cargo run -q --release | tee "${OUT:-${YAJNA_RUN_DIR:-/tmp}/out.log}"
