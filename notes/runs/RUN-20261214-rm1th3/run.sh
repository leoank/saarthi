#!/usr/bin/env bash
# EXP accounts: one conversation carried across two of the hub's Claude accounts, through the
# owner's hub, on this machine's node (it must be a node with a spawn root, named by NODE).
# Turns 1-2 under account A in one process; the process ended and the session resumed under
# account B for turns 3-4; then back under A for turn 5. Each turn's first API answer's usage
# (cache read and creation) is read from the session's transcript on this machine.
# Token names only; no token value is ever seen here. Writes under $OUT (live/, gitignored).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
OUT=${OUT:-$here/live}
NODE=${NODE:-rogue}
A=${A:-mrclmb}
B=${B:-bodygram}
ROOT=${ROOT:-$HOME/workspace}
rm -rf "$OUT"; mkdir -p "$OUT"
DIR=$ROOT/scratch/acct-exp-$(date +%s)
ctl() { saarthi ctl "$@"; }

turn() { # session prompt label
  local s=$1 p=$2 label=$3 seq
  ctl prompt "$NODE" "$s" "$p" >/dev/null
  ctl wait "$NODE" "$s" --timeout 300 >"$OUT/$label.reply" 2>"$OUT/$label.end"
  echo "$label $(date +%s) $(tr '\n' ' ' <"$OUT/$label.reply")" >>"$OUT/turns.txt"
}

S=$(ctl spawn "$NODE" "$DIR" --create --model haiku --claude-token "$A" --label exp=accounts)
echo "session $S in $DIR" | tee "$OUT/session.txt"
sleep 3
turn "$S" "Remember the number 4711. Reply with just: ok" t1-A
turn "$S" "What number did I ask you to remember? Reply with just the number." t2-A
ctl kill "$NODE" "$S" >/dev/null; sleep 3
ctl resume "$NODE" "$S" --model haiku --claude-token "$B" >/dev/null; sleep 3
turn "$S" "Still there? What number did I ask you to remember? Reply with just the number." t3-B
turn "$S" "Add one to it. Reply with just the number." t4-B
ctl kill "$NODE" "$S" >/dev/null; sleep 3
ctl resume "$NODE" "$S" --model haiku --claude-token "$A" >/dev/null; sleep 3
turn "$S" "And add one again. Reply with just the number." t5-A
ctl kill "$NODE" "$S" >/dev/null || true
ctl sessions --all 2>/dev/null | grep "$S" >"$OUT/hub-record.txt" || true

enc=$(printf '%s' "$DIR" | sed 's/[^A-Za-z0-9]/-/g')
T=$HOME/.claude/projects/$enc/$S.jsonl
cp "$T" "$OUT/transcript.jsonl"
python3 - "$OUT/transcript.jsonl" <<'EOF' | tee "$OUT/summary.txt"
import json,sys
seen=set(); prompt=None; rows=[]
for l in open(sys.argv[1]):
    d=json.loads(l); t=d.get('type')
    if t in ('session-owner','api-request-route'): print('line', json.dumps(d))
    if t=='user' and isinstance(d['message'].get('content'),str):
        prompt=d['message']['content'][:40]; first=True; continue
    if t=='assistant':
        m=d['message']; mid=m.get('id')
        if mid in seen: continue
        seen.add(mid); u=m.get('usage',{})
        print(f"{d['timestamp']} {m.get('model')} in={u.get('input_tokens')} cache_read={u.get('cache_read_input_tokens')} cache_create={u.get('cache_creation_input_tokens')} out={u.get('output_tokens')} :: {prompt}")
EOF
for f in "$OUT"/t*.reply; do echo "$(basename "$f"): $(cat "$f")"; done | tee -a "$OUT/summary.txt"
echo "===RESULT=== {\"turns\": $(wc -l <"$OUT/turns.txt" | tr -d ' ')}"
