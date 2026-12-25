#!/usr/bin/env bash
# The machine of vm.nix: vm.sh up | push | ssh [args...] | down. DIR is its scratch folder, under which its disk and key are.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; : "${DIR:?a scratch folder}"; port=${PORT:-22033}
mkdir -p "$DIR"
sh33() { ssh -F /dev/null -i "$DIR/key" -p "$port" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o IdentitiesOnly=yes -o IdentityAgent=none "$@"; }
case $1 in
up)
  [ -f "$DIR/key" ] || ssh-keygen -q -t ed25519 -N "" -C box33 -f "$DIR/key"
  vm=$(nix build --impure -f "$here/vm.nix" --argstr key "$(cat "$DIR/key.pub")" --argstr dir "$DIR" --arg port "$port" --no-link --print-out-paths)
  cd "$DIR" && nohup "$vm/bin/run-box33-vm" </dev/null >"$DIR/console.log" 2>&1 & echo $! >"$DIR/pid"
  for _ in $(seq 120); do sh33 -o ConnectTimeout=2 tester@127.0.0.1 true 2>/dev/null && exit 0; sleep 1; done
  echo "no answer; see $DIR/console.log" >&2; exit 1 ;;
push) tar -C "$here" -c --exclude box --exclude __pycache__ . | sh33 tester@127.0.0.1 'rm -rf spike; mkdir spike; tar -xf - -C spike 2>/dev/null' ;;
ssh) shift; sh33 "${OPTS[@]:-"-T"}" tester@127.0.0.1 "$@" ;;
down) sh33 tester@127.0.0.1 sudo systemctl poweroff || true; sleep 3; pkill -P "$(cat "$DIR/pid")" 2>/dev/null || true ;;
esac
