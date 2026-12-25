#!/bin/sh
# Whether the three programs of a release work together on this machine: a hub and a node linked on loopback, a command run on
# the node, a session with a stand-in for claude, and the Go library's own start. Needs only sh and the usual tools; its
# files are in a folder of its own, its ports are not the usual ones, and everything it started ends with it.
#   smoke.sh <folder with saarthi, saarthi-node and saarthi-hub>
set -eu
bin=$(cd "$1" && pwd)
dir=$(mktemp -d /tmp/saarthi-smoke.XXXXXX)
pids=
end() {
  code=$?
  [ $code = 0 ] || for l in "$dir"/*.log; do echo "== $l"; tail -n 20 "$l"; done
  # shellcheck disable=SC2086
  [ -z "$pids" ] || kill $pids 2>/dev/null || true
  wait
  rm -rf "$dir"
  exit $code
}
trap end EXIT
trap 'exit 1' INT TERM
until_says() { # <what for> <seconds> <command>...: until the command succeeds
  what=$1 left=$2
  shift 2
  until "$@"; do
    left=$((left - 1))
    [ $left -gt 0 ] || { echo "FAILED: $what"; exit 1; }
    sleep 1
  done
  echo "ok: $what"
}
in_log() { grep -q "$2" "$dir/$1.log" 2>/dev/null; }
ctl() { "$bin/saarthi" ctl --direct --hub http://127.0.0.1:17700 --token-file "$dir/client" "$@"; }

umask 077
export HOME="$dir/home" SHELL=/bin/sh
# No control server: only that the library starts is looked at, and it sends its logs nowhere.
export TS_CONTROL_URL=http://127.0.0.1:1 TS_NO_LOGS_NO_SUPPORT=true
mkdir -p "$HOME/.claude" "$dir/work/repo"
echo "box ntok" > "$dir/nodes" && echo ntok > "$dir/node"
echo "me ctok" > "$dir/clients" && echo ctok > "$dir/client"
echo "tskey-none" > "$dir/key"
cat > "$dir/claude" <<C
#!/bin/sh
while IFS= read -r line; do
  echo "\$line" >> "$dir/claude.log"
  case "\$line" in *'"type":"user"'*) echo '{"type":"result","subtype":"success"}' ;; esac
done
C
chmod 700 "$dir/claude"

for p in saarthi saarthi-node saarthi-hub; do "$bin/$p" --version; done
"$bin/saarthi-hub" --listen 127.0.0.1:17700 --db "$dir/hub.db" --node-tokens "$dir/nodes" --client-tokens "$dir/clients" \
  --tailnet smoke="$dir/key" > "$dir/hub.log" 2>&1 &
pids="$pids $!"
until_says "the hub serves" 20 in_log hub "hub serving"
until_says "the tailnet's library starts" 20 in_log hub "tsnet starting"
"$bin/saarthi-node" serve --hub http://127.0.0.1:17700 --token-file "$dir/node" --name box --hook-addr 127.0.0.1:17777 \
  --state-dir "$dir/state" --shells-socket "$dir/shells.sock" --wrapper-socket "$dir/wrap.sock" --claude "$dir/claude" \
  --spawn-root "$dir/work" --terminal > "$dir/node.log" 2>&1 &
pids="$pids $!"
until_says "the node is linked" 20 in_log node "registered with the hub"
ctl nodes | grep connected
[ "$("$bin/saarthi" connect --direct --hub http://127.0.0.1:17700 --token-file "$dir/client" box 'echo from there')" = "from there" ]
echo "ok: a command on the node"
session=$(ctl spawn box "$dir/work/repo" "write the tests")
until_says "a session has its prompt" 20 in_log claude "write the tests"
ctl kill box "$session"
echo "ok: all of it"
