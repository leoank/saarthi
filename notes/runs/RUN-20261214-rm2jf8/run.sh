#!/usr/bin/env bash
# EXP fork: a session moved to another directory (standing in for another machine) and
# resumed there. Runs from the repo root on a machine with a saarthi node; Haiku turns under
# the hub's Claude token $TOKEN through `saarthi run` (the machine's own login is not needed).
# Writes everything under $OUT (default: this run's live/ directory, gitignored).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
OUT=${OUT:-$here/live}
rm -rf "$OUT"; mkdir -p "$OUT"
W=$(mktemp -d "${TMPDIR:-/tmp}/forkexp.XXXX")
W=$(cd "$W" && pwd -P)
A=$W/machine-a/proj
B=$W/machine-b/work/proj
mkdir -p "$A"
enc() { printf '%s' "$1" | sed 's/[^A-Za-z0-9]/-/g'; }
CFG=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
PA=$CFG/projects/$(enc "$A")
PB=$CFG/projects/$(enc "$B")
echo "A=$A" >"$OUT/paths"; echo "B=$B" >>"$OUT/paths"

TOKEN=${TOKEN:-mrclmb}
ask() { # dir, session flags..., prompt
  local dir=$1; shift
  # SAARTHI_RUN unset: run from inside a wrapped session, saarthi run would exec claude bare.
  (cd "$dir" && env -u SAARTHI_RUN saarthi run --claude-token "$TOKEN" -- -p --model haiku --output-format json "$@" </dev/null | tr -d '\r')
}

# On A: memory, a file, and a first turn that asks it to remember a word.
mkdir -p "$PA/memory"
printf -- '- [Codeword](codeword.md) — the project codeword\n' >"$PA/memory/MEMORY.md"
printf -- '---\nname: codeword\ndescription: the codeword\nmetadata:\n  type: project\n---\n\nThe project codeword is LANTERN.\n' >"$PA/memory/codeword.md"
echo "from A" >"$A/note.txt"
S=$(uuidgen | tr A-Z a-z)
ask "$A" --session-id "$S" "Remember the word ORCHID for later. Reply with just: ok" >"$OUT/a-turn1.json"
cp "$PA/$S.jsonl" "$OUT/a-transcript.jsonl"
python3 - "$OUT/a-transcript.jsonl" >"$OUT/a-line-types.txt" <<'EOF'
import json,sys,collections
c=collections.Counter(json.loads(l).get('type') for l in open(sys.argv[1]))
print(dict(c))
EOF

# B is A's directory copied (a clone of the repo on the other machine).
mkdir -p "$(dirname "$B")"; cp -R "$A" "$B"

Q="Answer in exactly four lines: 1) the working directory your environment info names; 2) the word I asked you to remember; 3) the project codeword from your memory, or none; 4) the contents of note.txt read with a tool."

# make CASE FILTER REWRITE MEMORY: writes a new session's transcript under B's project dir
make() {
  local case=$1 filter=$2 rewrite=$3 memory=$4
  local N; N=$(uuidgen | tr A-Z a-z)
  mkdir -p "$PB"
  python3 - "$PA/$S.jsonl" "$PB/$N.jsonl" "$S" "$N" "$A" "$B" "$filter" "$rewrite" <<'EOF'
import json,sys
src,dst,old,new,a,b,filt,rew=sys.argv[1:]
out=[]
for l in open(src):
    d=json.loads(l)
    if filt=='uuid' and 'uuid' not in d: continue   # what the hub keeps and rebuilds (ADR-0066)
    s=l.rstrip('\n').replace(old,new)
    if rew=='yes': s=s.replace(a,b)
    out.append(s)
open(dst,'w').write('\n'.join(out)+'\n')
EOF
  rm -rf "$PB/memory"
  if [ "$memory" = yes ]; then cp -R "$PA/memory" "$PB/memory"; fi
  if [ "$memory" = beacon ]; then # B's own memory, another codeword
    mkdir -p "$PB/memory"
    printf -- '- [Codeword](codeword.md) — the project codeword\n' >"$PB/memory/MEMORY.md"
    printf -- '---\nname: codeword\ndescription: the codeword\nmetadata:\n  type: project\n---\n\nThe project codeword is BEACON.\n' >"$PB/memory/codeword.md"
  fi
  echo "$N"
}

run_case() { # name filter rewrite memory extra-flags...
  local name=$1 filter=$2 rewrite=$3 memory=$4; shift 4
  local N; N=$(make "$name" "$filter" "$rewrite" "$memory")
  local t0=$(date +%s)
  if ask "$B" --resume "$N" "$@" "$Q" >"$OUT/$name.json" 2>"$OUT/$name.err"; then st=ok; else st=fail; fi
  python3 - "$OUT/$name.json" "$name" "$st" "$filter" "$rewrite" "$memory" "$*" <<'EOF' | tee -a "$OUT/summary.txt"
import json,sys
p,name,st,f,r,m,extra=sys.argv[1:]
try:
    j=json.load(open(p)); res=j.get('result','').replace('\n',' | '); u=j.get('usage',{})
except Exception as e:
    res=f'(no json: {e})'; u={}
print(f"{name}: {st} lines={f} rewrite={r} memory={m} flags=[{extra}] cache_read={u.get('cache_read_input_tokens')} -> {res}")
EOF
  cp "$PB/$N.jsonl" "$OUT/$name-transcript.jsonl" 2>/dev/null || true
}

# 1: the whole transcript, paths untouched, no memory moved
run_case c1-whole-asis all no no
# 2: the whole transcript, A's path rewritten to B's everywhere, memory moved
run_case c2-whole-rewritten all yes yes
# 3: only the lines the hub keeps (uuid lines), paths untouched, memory moved
run_case c3-hub-asis uuid no yes
# 4: only the lines the hub keeps, paths rewritten, memory moved
run_case c4-hub-rewritten uuid yes yes
# 5: as 2, with the system prompt rendered fresh
run_case c5-whole-rewritten-fresh all yes yes --system-prompt-snapshot off
# 6: as 1, with the system prompt rendered fresh
run_case c6-whole-asis-fresh all no yes --system-prompt-snapshot off
# 7: only the lines the hub keeps, as is, no memory moved
run_case c7-hub-asis-nomem uuid no no
# 8: the whole transcript as is, and B with a memory of its own (BEACON) beside A's (LANTERN)
run_case c8-whole-asis-bmem all no beacon
# 9: the whole transcript rewritten, no memory moved, A's memory still on disk
run_case c9-whole-rewritten-nomem all yes no
# 10: the hub's lines rewritten, B with a memory of its own
run_case c10-hub-rewritten-bmem uuid yes beacon

rm -rf "$W" "$PA" "$PB"
echo "===RESULT=== {\"cases\": $(wc -l <"$OUT/summary.txt" | tr -d ' ')}"
