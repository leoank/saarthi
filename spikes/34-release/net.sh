#!/usr/bin/env bash
# For a command in a network namespace of its own: a loopback, and an interface with an address and a route that lead nowhere,
# as tsnet waits for ever on a machine that has only a loopback. A namespace always, as the aarch64 builders give a build the
# machine's own network, where a live saarthi-node has port 7777.
set -e
[ "$(readlink /proc/self/ns/net)" != "${OUTER_NET:?}" ] || { echo "not a namespace of its own" >&2; exit 1; }
ip link set lo up
for kind in dummy bridge "veth peer name there" ifb; do
  # shellcheck disable=SC2086
  ip link add here type $kind 2>&1 && break
done
if ip addr add 10.99.0.1/24 dev here; then
  ip link set there up 2>/dev/null || true
  ip link set here up
  ip route add default via 10.99.0.2
fi
exec "$@"
