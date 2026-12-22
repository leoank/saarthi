#!/usr/bin/env bash
# EXP-20261222-rr5m5s, after: the same app and measures as RUN-20261222-rr5m88's script, with
# saarthi-node's heavy parts behind features. First no features and all of them, one after
# the other with the machine otherwise idle, each app also running a job against a hub on
# loopback; then each feature alone, four builds at once, whose times therefore mean nothing.
# Run from the repo root in the dev shell, with target/debug/saarthi-hub built.
set -euo pipefail
measure=notes/runs/RUN-20261222-rr5m88/run.sh
E2E=1 "$measure" none default
for f in tailnet changes shells sandbox; do CARGO_BUILD_JOBS=4 "$measure" "$f" & done
wait
