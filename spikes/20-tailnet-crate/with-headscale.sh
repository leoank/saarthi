#!/usr/bin/env bash
# Runs a command beside a control server of its own (headscale, from the flake's nixpkgs) on
# loopback, with a reusable key of its making, so that a tsnet identity joins a tailnet that is
# this directory's alone and no key of anybody's is needed:
#   with-headscale.sh <scratch directory> <command>...
# The command finds the control server in TS_CONTROL_URL and the key's file in
# SAARTHI_TAILNET_AUTHKEY_FILE, and headscale's own command line in HEADSCALE. Everything ends
# with it.
set -euo pipefail
dir=$1; shift
rm -rf "$dir"; mkdir -p "$dir"; dir=$(cd "$dir" && pwd)
hs=$(nix build --no-link --print-out-paths --inputs-from . nixpkgs#headscale)/bin/headscale
port=${HS_PORT:-18470}
cat > "$dir/derp.yaml" <<Y
regions:
  900:
    regionid: 900
    regioncode: here
    regionname: here
    nodes:
      - {name: 900a, regionid: 900, hostname: 127.0.0.1, ipv4: 127.0.0.1, ipv6: none, derpport: $port, stunport: $((port + 3)), insecurefortests: true}
Y
cat > "$dir/config.yaml" <<Y
server_url: http://127.0.0.1:$port
listen_addr: 127.0.0.1:$port
metrics_listen_addr: 127.0.0.1:$((port + 1))
grpc_listen_addr: 127.0.0.1:$((port + 2))
noise: {private_key_path: $dir/noise.key}
prefixes: {v4: 100.64.0.0/10, v6: "fd7a:115c:a1e0::/48", allocation: sequential}
derp:
  server: {enabled: false}
  urls: []
  paths: [$dir/derp.yaml]
  auto_update_enabled: false
disable_check_updates: true
database: {type: sqlite, sqlite: {path: $dir/db.sqlite}}
log: {level: info}
dns: {magic_dns: true, base_domain: spike.internal, override_local_dns: false, nameservers: {global: []}}
unix_socket: /tmp/hs-$$.sock
unix_socket_permission: "0700"
logtail: {enabled: false}
Y
"$hs" -c "$dir/config.yaml" serve > "$dir/headscale.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null; wait $pid 2>/dev/null; rm -f /tmp/hs-$$.sock' EXIT
until "$hs" -c "$dir/config.yaml" users create spike > "$dir/user.log" 2>&1; do
  kill -0 $pid 2>/dev/null || { cat "$dir/headscale.log" >&2; exit 1; }
  sleep 0.2
done
"$hs" -c "$dir/config.yaml" preauthkeys create -u 1 --reusable --ephemeral -e 1h 2>/dev/null | tail -1 > "$dir/key"
chmod 600 "$dir/key"
# tsnet sends its logs to Tailscale unless told not to.
HEADSCALE="$hs -c $dir/config.yaml" \
  TS_CONTROL_URL=http://127.0.0.1:$port TS_NO_LOGS_NO_SUPPORT=true SAARTHI_TAILNET_AUTHKEY_FILE=$dir/key "$@"
