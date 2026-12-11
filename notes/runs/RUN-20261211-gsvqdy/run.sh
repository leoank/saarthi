#!/bin/sh
# RUN-20261211-gsvqdy for EXP-20261110-g5mh7g: does one `claude setup-token` token serve
# sessions on several machines at once? Read from the hub's own record of real use rather
# than a staged run: every session the hub knows, with its machine, the hub token it ran
# under and its start and end, then for each token the machines it ran on and the longest
# time two of its sessions on different machines ran at once. Writes live/sessions.json
# (raw, kept out of git: it names accounts and folders) and prints only counts.
#
# Usage, from the repo root: notes/runs/RUN-20261211-gsvqdy/run.sh
# Needs: `saarthi ctl`'s config (~/.config/saarthi/ctl.toml) for a hub, nix for grpcurl.
set -eu
cd "$(git rev-parse --show-toplevel)"
run=$PWD/notes/runs/RUN-20261211-gsvqdy
mkdir -p "$run/live"
conf=$HOME/.config/saarthi/ctl.toml
hub=$(sed -n 's/^hub *= *"\(.*\)"/\1/p' "$conf" | sed 's#^http://##')
token_file=$(sed -n 's/^token_file *= *"\(.*\)"/\1/p' "$conf")
token_file=${token_file:-$HOME/.config/saarthi/client-token}
case $token_file in "~"*) token_file=$HOME${token_file#\~} ;; esac
nix run nixpkgs#grpcurl -- -plaintext -import-path crates/proto/proto -proto saarthi/control/v1/control.proto \
  -H "authorization: Bearer $(tr -d '\n' < "$token_file")" -d '{"include_ended": true}' \
  "$hub" saarthi.control.v1.ControlService/ListSessions > "$run/live/sessions.json"
python3 -I - "$run/live/sessions.json" <<'PY'
import json, sys, time
s = [x for x in json.load(open(sys.argv[1]))["sessions"] if x.get("claudeToken")]
now = int(time.time() * 1000)
iv = [(x["claudeToken"], x["nodeId"], int(x.get("startedMs", 0)), int(x.get("endedMs") or now)) for x in s]
tokens = sorted({t for t, *_ in iv})
print(f"sessions under a hub token: {len(s)}; tokens: {len(tokens)}")
for i, tok in enumerate(tokens):
    mine = [v for v in iv if v[0] == tok]
    nodes = {v[1] for v in mine}
    over = max((min(a[3], b[3]) - max(a[2], b[2]) for a in mine for b in mine if a[1] != b[1]), default=0)
    print(f"token {i + 1}: {len(mine)} sessions on {len(nodes)} machines; longest overlap on two machines {max(over, 0) / 3.6e6:.1f} h")
PY
