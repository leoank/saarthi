#!/usr/bin/env bash
# The change in the order `nodes`. Needs BINS, the folder that spikes/44-to-0.31/build.sh filled at this commit.
set -euo pipefail
. "$BINS/env"
python3 -u spikes/44-to-0.31/rehearse.py "$OLD" "$NEW" "$HUB30" "$HUB31" "$GRPC" "$V300" nodes | tee "${YAJNA_RUN_DIR:-$(dirname "$0")}/out.txt"
