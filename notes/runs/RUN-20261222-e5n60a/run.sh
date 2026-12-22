#!/usr/bin/env bash
# EXP-20261222-e14df0, RUN C: does `/model <full id>` typed into an interactive Claude Code
# under `saarthi run` switch it, as the node types it for a wrapped session (link.rs)?
# A detached tmux session runs `saarthi run --claude-token ACCOUNT -- --model haiku` in a
# fresh directory. Case 1: `/model MODEL` before any turn. Then one turn, and case 2:
# `/model haiku` after it, where Claude Code may ask to confirm. Each pane is kept under
# live/; the transcript's models are read back. Claude Code saves a /model choice as the
# user's default (~/.claude/settings.json `model`), so the script restores that key. Costs
# two or three one-word turns.
set -euo pipefail
here=notes/runs/RUN-20261222-e5n60a
out=$PWD/$here/live; rm -rf "$out"; mkdir -p "$out"
work=$(mktemp -d); t=e5n60a
MODEL=${MODEL:-claude-opus-5-6}
settings=$HOME/.claude/settings.json
before=$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])).get("model")))' "$settings")
restore() { python3 - "$settings" "$before" <<'PY'
import json, sys
p, v = sys.argv[1], json.loads(sys.argv[2]); s = json.load(open(p))
if v is None: s.pop("model", None)
else: s["model"] = v
open(p, "w").write(json.dumps(s, indent=2) + "\n")
PY
}
trap 'tmux kill-session -t '$t' 2>/dev/null || true; restore' EXIT
tmux kill-session -t $t 2>/dev/null || true
tmux new-session -d -s $t -x 160 -y 48 -c "$work" "env -u SAARTHI_RUN saarthi run --claude-token ${ACCOUNT:-mrclmb} -- --model haiku"
snap() { tmux capture-pane -p -t $t > "$out/$1.txt"; }
type_line() { tmux send-keys -t $t -l "$1"; sleep 1; tmux send-keys -t $t Enter; }
sleep 8; snap start
if grep -qi "trust" "$out/start.txt"; then tmux send-keys -t $t Down; sleep 1; tmux send-keys -t $t Enter; sleep 6; fi
snap ready
type_line "/model $MODEL"; sleep 4; snap case1
type_line "Reply with just the word one."; sleep 25; snap turn1
type_line "/model haiku"; sleep 4; snap case2
case2_dialog=$(grep -c "Switch model?" "$out/case2.txt" || true)
python3 - "$work" "$out" "$MODEL" "$case2_dialog" <<'PY'
import glob, json, os, sys
work, out, want, dialog = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
real = os.path.realpath(work)
cands = [p for d in {work, real} for p in glob.glob(os.path.expanduser("~/.claude/projects/" + d.replace("/", "-").replace(".", "-") + "/*.jsonl"))]
models, outputs = [], []
for p in cands:
    for l in open(p):
        v = json.loads(l)
        if v.get("type") == "assistant": models.append(v["message"].get("model"))
        c = (v.get("message") or {}).get("content")
        if isinstance(c, str) and "local-command-stdout" in c: outputs.append(c[:160])
c1 = open(f"{out}/case1.txt").read()
print("case 1 pane:", [x.strip() for x in c1.splitlines() if "odel" in x][-3:])
print("command outputs:", outputs)
print("===RESULT===", json.dumps({"transcripts": len(cands), "turn_models": models,
      "case1_switched": bool(models) and models[0] == want, "case1_dialog": "Switch model?" in c1,
      "case2_dialog": dialog not in ("", "0")}))
PY
