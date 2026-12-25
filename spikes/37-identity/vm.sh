#!/usr/bin/env bash
# EXP-20261225-fwr5m5 on Linux: the machine of vm.nix is built and started, peer.py run in it, and it is stopped again.
# DIR is its scratch folder; PORT, on loopback, its ssh.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
DIR=${DIR:-$(mktemp -d /tmp/id37.XXXX)}
port=${PORT:-22044}
[ -f "$DIR/key" ] || ssh-keygen -q -t ed25519 -N "" -C id37 -f "$DIR/key"
vm=$(nix build --impure -f "$here/vm.nix" --argstr key "$(cat "$DIR/key.pub")" --argstr dir "$DIR" --arg port "$port" --no-link --print-out-paths)
(cd "$DIR" && exec "$vm/bin/run-id37-vm" </dev/null >"$DIR/console.log" 2>&1) &
pid=$!
into() { ssh -F /dev/null -i "$DIR/key" -p "$port" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o IdentitiesOnly=yes -o IdentityAgent=none -o ConnectTimeout=2 tester@127.0.0.1 "$@"; }
trap 'into sudo systemctl poweroff 2>/dev/null || true; wait $pid 2>/dev/null || true' EXIT
for _ in $(seq 120); do into true 2>/dev/null && break; sleep 1; done
into 'cat > /tmp/peer.py' <"$here/peer.py"
into 'uname -r; python3 /tmp/peer.py'
