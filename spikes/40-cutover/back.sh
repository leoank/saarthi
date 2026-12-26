#!/usr/bin/env bash
# On the hub's machine, after there.sh: back.sh <the same directory> <0.29.4's saarthi-hub> <today's> <ask> <a python3>. Both hubs on their file of x1/, asked the
# same; the guide's way back; moving again. Loopback, in no tailnet; the tokens are made up here. Counts, sizes and times only.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); cd "$1/x1"; old=$2 new=$3 ask=$4 py=$5
echo "none $(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' ')" > nodes; echo "c $(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' ')" > clients; cut -d' ' -f2 clients > token; chmod 600 nodes clients token
pid=; trap '[ -z "$pid" ] || kill $pid 2>/dev/null || true' EXIT
run() { "$py" -I "$here/timed.py" "$@"; }
q() { "$py" -I -c 'import sqlite3, sys; print(*sqlite3.connect("file:" + sys.argv[1] + "?mode=ro", uri=True).execute(sys.argv[2]).fetchone())' "$@"; }
serve() { # <hub> <port>
  ! (exec 3<> /dev/tcp/127.0.0.1/$2) 2>/dev/null || { echo "somebody has port $2"; exit 1; }
  t=$(date +%s%N); nice -n 19 "$1" --listen 127.0.0.1:$2 --db hub.db --node-tokens nodes --client-tokens clients > hub.log 2>&1 & pid=$!
  until (exec 3<> /dev/tcp/127.0.0.1/$2) 2>/dev/null; do kill -0 $pid || { echo "it did not start; hub.log says why"; exit 1; }; sleep .05; done
  echo "$("$1" --version) answers after $((($(date +%s%N) - t) / 1000000)) ms"; }
stop() { grep VmHWM /proc/$pid/status; kill -TERM $pid; wait $pid && echo "exit 0" || echo "exit $?"; pid=; ls hub.db*; echo "warnings and errors in its log: $(grep -cE ' WARN| ERROR' hub.log || true)"; }
long="SELECT node_id, session_id FROM events GROUP BY 1, 2 ORDER BY count(*) DESC LIMIT 1"
read -r node own < <(q v1/hub.db "$long")
sid=$(q hub.db "SELECT id FROM sessions WHERE node_id = '$node' AND harness_session = '$own'")
echo "== the new hub on what was moved"; echo "$(q hub.db 'PRAGMA integrity_check'), $(q hub.db "SELECT count(*) FROM pragma_foreign_key_check") foreign keys astray"
serve "$new" 7931; "$ask" http://127.0.0.1:7931 token new.txt "$node" "$sid"
read -r dnode did down < <(q hub.db "SELECT node_id, id, harness_session FROM sessions WHERE ended_ms IS NOT NULL AND lines BETWEEN 50 AND 500 AND id NOT IN (SELECT parent_id FROM sessions) ORDER BY n LIMIT 1")
"$ask" http://127.0.0.1:7931 token delete "$dnode" "$did"; stop
# The guide's way back.
echo "== the way back"; mkdir v2 && mv hub.db* v2/; run cp v1/hub.db* .; run sync
serve "$old" 7932; "$ask" http://127.0.0.1:7932 token old.txt "$node" "$own"; stop
echo "$(q hub.db 'PRAGMA integrity_check')"; sha256sum v1/hub.db | cut -c1-16
echo "== the figures of the statistics, both hubs'"; "$py" -I "$here/figures.py" old.txt new.txt
echo "== moved again"; mkdir v3 && mv hub.db* v3/; run "$new" migrate-v1 v3/hub.db hub.db | tail -1
nice -n 19 "$py" -I "$here/compare.py" v3/hub.db hub.db | tail -1
run "$new" delete-again v2/hub.db hub.db
echo "the session deleted in between: $(q hub.db "SELECT count(*) FROM sessions WHERE harness_session = '$down'") left, of $(q hub.db "SELECT count(*) FROM sessions")"
serve "$new" 7931; stop
rm -f nodes clients token hub.log
