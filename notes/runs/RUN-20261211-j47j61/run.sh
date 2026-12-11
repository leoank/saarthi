#!/bin/sh
# RUN-20261211-j47j61 for EXP-20261211-j444nn: the CLI's own tailnet identity, through the
# probe on the app's path (crates/core/examples/tailnet_probe.rs). Writes to live/ (kept out
# of git): a cold join, five warm starts in turn, two probes on one identity at once, and a
# second started mid-run of the first; then prints the summary lines.
#
# Usage, from the repo root, in the dev shell: notes/runs/RUN-20261211-j47j61/run.sh
# Needs: the node's tailnet auth key (~/.config/saarthi/tailnet-authkey, reusable) and this
# client's hub token (~/.config/saarthi/client-token); the hub on the tailnet as saarthi-hub.
# Joins the tailnet as `saarthi-cli-exp`, a device to remove afterwards.
set -eu
cd "$(git rev-parse --show-toplevel)"
run=$PWD/notes/runs/RUN-20261211-j47j61
rm -rf "$run/live"; mkdir -p "$run/live"
state=$(mktemp -d "${TMPDIR:-/tmp}/cli-tailnet.XXXX")
key=${SAARTHI_EXP_AUTHKEY:-$HOME/.config/saarthi/tailnet-authkey}
token=${SAARTHI_EXP_TOKEN:-$HOME/.config/saarthi/client-token}
hub=${SAARTHI_EXP_HUB:-http://saarthi-hub:7700}
cargo build -q --release -p saarthi-core --example tailnet_probe
probe=$PWD/target/release/examples/tailnet_probe
p() { "$probe" "$state" saarthi-cli-exp "$key" "$hub" "$token" "$@"; }

echo "== cold join" | tee "$run/live/out.txt"
p --label cold >> "$run/live/out.txt" 2>> "$run/live/err.txt"
echo "== five warm starts" >> "$run/live/out.txt"
for i in 1 2 3 4 5; do p --label "warm$i" >> "$run/live/out.txt" 2>> "$run/live/err.txt"; done
echo "== two at once, 60 s each" >> "$run/live/out.txt"
p --hold 60 --label A > "$run/live/a.txt" 2>> "$run/live/err.txt" &
pa=$!
p --hold 60 --label B > "$run/live/b.txt" 2>> "$run/live/err.txt" &
pb=$!
wait $pa || true; wait $pb || true
echo "== a second mid-run of the first" >> "$run/live/out.txt"
p --hold 60 --label C > "$run/live/c.txt" 2>> "$run/live/err.txt" &
pc=$!
sleep 20
p --hold 30 --label D > "$run/live/d.txt" 2>> "$run/live/err.txt" || true
wait $pc || true
grep -h -E "start=|held=" "$run/live/out.txt" "$run/live/a.txt" "$run/live/b.txt" "$run/live/c.txt" "$run/live/d.txt"
rm -rf "$state"
