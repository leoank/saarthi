#!/usr/bin/env bash
# EXP-20261216-jbnhg2: what a node restart resends, and how fast the hub's schema stores it.
# Run from the repo root on the node's machine, inside `nix develop`. Reads the live
# sessions' transcripts (private: only counts and timings are printed; the scratch database
# goes under the run's live/, which its .gitignore keeps out of git).
set -euo pipefail
out=notes/runs/RUN-20261216-jbp8fd/live
rm -rf "$out"; mkdir -p "$out"

# 1. The live sessions on this node and their transcripts' size, subagent files included.
node=${NODE_ID:-$(saarthi ctl sessions | awk '{print $1}' | sort | uniq -c | sort -rn | awk 'NR==1{print $2}')}
lines=0; bytes=0; files=0
for id in $(saarthi ctl sessions | awk -v n="$node" '$1==n {print $2}'); do
  for f in $(find "$HOME/.claude/projects" -path "*$id*" -name '*.jsonl' 2>/dev/null); do
    files=$((files+1))
    lines=$((lines+$(wc -l <"$f")))
    bytes=$((bytes+$(wc -c <"$f")))
    echo "$f" >>"$out/files.txt"
  done
done
echo "resent: files=$files lines=$lines bytes=$bytes"

# 2. The hub's schema in a scratch database, and real lines replayed as events.
sample=$out/sample.jsonl
while IFS= read -r f; do cat "$f"; done <"$out/files.txt" | head -n "${N:-4000}" >"$sample" || true
n=$(wc -l <"$sample")
mk() {
  db=$1; rm -f "$db"*
  for m in crates/hub/migrations/*.sql; do sqlite3 "$db" <"$m" >/dev/null; done
  sqlite3 "$db" 'PRAGMA journal_mode=WAL;' >/dev/null
}
# One INSERT per line, as Db::store_event does; kind and line_id as the node sets them.
python3 - "$sample" "$out/inserts.sql" <<'PY'
import json, sys
src, dst = sys.argv[1], sys.argv[2]
with open(src) as f, open(dst, 'w') as o:
    for k, line in enumerate(f):
        line = line.rstrip('\n')
        try: v = json.loads(line)
        except Exception: continue
        kind = v.get('type', '')
        lid = v.get('uuid') or f'x{k}'
        q = lambda s: "'" + s.replace("'", "''") + "'"
        o.write(f"INSERT INTO events (node_id, seq, session_id, time_ms, source, kind, payload, line_id) VALUES ('n', {k+1}, 's', 0, 'EVENT_SOURCE_TRANSCRIPT', {q(kind)}, {q(line)}, {q(lid)}) ON CONFLICT DO NOTHING;\n")
PY
# Duplicates: the same lines again under new seqs.
sed -E 's/VALUES \(.n., ([0-9]+),/VALUES ('"'"'n'"'"', 1000000+\1,/' "$out/inserts.sql" >"$out/dups.sql"

run() { # label, sync, file, batched
  local db=$out/$1.db t0 t1
  mk "$db"
  if [ "$5" = dup ]; then { echo "BEGIN;"; cat "$out/inserts.sql"; echo "COMMIT;"; } | sqlite3 "$db" >/dev/null; fi
  t0=$(python3 -c 'import time; print(time.time())')
  if [ "$4" = batch ]; then
    { echo "PRAGMA synchronous=$2; BEGIN;"; cat "$3"; echo "COMMIT;"; } | sqlite3 "$db" >/dev/null
  else
    { echo "PRAGMA synchronous=$2;"; cat "$3"; } | sqlite3 "$db" >/dev/null
  fi
  t1=$(python3 -c 'import time; print(time.time())')
  python3 -c "print('$1: %d events in %.2f s = %.0f/s' % ($n, $t1-$t0, $n/($t1-$t0)))"
}
run new-each-full FULL "$out/inserts.sql" each new
run new-each-normal NORMAL "$out/inserts.sql" each new
run new-batch-full FULL "$out/inserts.sql" batch new
run dup-each-full FULL "$out/dups.sql" each dup
# 3. The same over a link on loopback: a hub process and a node's link, new lines then the
# same lines again, as a restarted node resends them.
cargo test -q -p saarthi-hub --test backlog -- --ignored --nocapture resend_rate 2>&1 | grep -E '^(new|duplicate):'
echo "===RESULT=== {\"files\": $files, \"lines\": $lines, \"bytes\": $bytes, \"sample\": $n}"
