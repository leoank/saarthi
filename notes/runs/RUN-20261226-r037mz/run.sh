#!/usr/bin/env bash
# How long the hub is away for a record of 1.3 and of 3.6 GB. Needs BINS, as the others, and 8 GB of room in /tmp.
set -euo pipefail
. "$BINS/env"
here=${YAJNA_RUN_DIR:-$(dirname "$0")}
d=$(mktemp -d /tmp/lg.XXXX); trap 'rm -rf "$d"' EXIT
for gb in 1.3 3.6; do
  rm -rf "$d"/*
  # The record of a real 0.30.1, stopped; rehearse.py leaves it there.
  RECORD=$d UNTIL=record python3 -u spikes/44-to-0.31/rehearse.py "$OLD" "$NEW" "$HUB30" "$HUB31" "$GRPC" "$V300" hub > /dev/null
  python3 spikes/44-to-0.31/large.py "$d/hub.db" $gb
  python3 spikes/44-to-0.31/size.py "$OLD_HUB" "$NEW_HUB" "$GRPC" "$d"
done | tee "$here/out.txt"
