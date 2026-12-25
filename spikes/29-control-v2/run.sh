#!/bin/sh
# EXP-20261225-4b44z6. Run in the dev shell; prints a line for each prediction.
cd "$(dirname "$0")" || exit 1
export CARGO_INCREMENTAL=0
cargo build -q --examples || exit 1
cargo test --test three -- --nocapture --test-threads=1 2>&1 | grep -E '^P[0-9]|(^|\.\.\. )(P[0-9]|ok|FAILED)|panicked|left:|right:|never|test result|error' 
echo "P2 the same as yajna's rustfmt writes it (its defaults): $(sed '1,/---- the driver ----/d' src/yajna.rs |
  rustfmt --edition 2024 --config max_width=100,use_small_heuristics=Default | grep -c .) lines"
