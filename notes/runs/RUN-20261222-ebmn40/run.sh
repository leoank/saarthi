#!/usr/bin/env bash
# EXP-20261222-e14df0, RUN D: the sequence the node would type to switch a wrapped
# session's model and effort, as its wrapper types (text, then "\r"): `/model MODEL`, an
# Enter after a pause (confirming "Switch model?" when it opens, nothing when it does not),
# `/effort low`; then `model` in ~/.claude/settings.json put back as it was, and a turn.
# Case 1 before any turn (no dialog: does the extra Enter do nothing?), case 2 after one
# (the dialog). Does the turn come from MODEL at low effort, and does putting the default
# back leave the running session on MODEL? Under the hub's ACCOUNT (default mrclmb); costs
# three one-word turns. Restores the settings key on exit.
set -euo pipefail
here=notes/runs/RUN-20261222-ebmn40
out=$PWD/$here/live; rm -rf "$out"; mkdir -p "$out"
work=$(mktemp -d); t=ebmn40
settings=$HOME/.claude/settings.json
key() { python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])).get("model")))' "$settings"; }
put() { python3 - "$settings" "$1" <<'PY'
import json, sys
p, v = sys.argv[1], json.loads(sys.argv[2]); s = json.load(open(p))
if v is None: s.pop("model", None)
else: s["model"] = v
open(p, "w").write(json.dumps(s, indent=2) + "\n")
PY
}
before=$(key)
trap 'tmux kill-session -t '$t' 2>/dev/null || true; put "$before"' EXIT
tmux kill-session -t $t 2>/dev/null || true
tmux new-session -d -s $t -x 160 -y 48 -c "$work" "env -u SAARTHI_RUN saarthi run --claude-token ${ACCOUNT:-mrclmb} -- --model haiku"
snap() { tmux capture-pane -p -t $t > "$out/$1.txt"; }
typed() { tmux send-keys -t $t -l "$1"; sleep 0.3; tmux send-keys -t $t Enter; }
switch() {  # model, effort, label
  typed "/model $1"; sleep 1.5; snap "$3-dialog"; tmux send-keys -t $t Enter; sleep 1.5
  echo "$3 settings after switch: $(key)" >> "$out/settings.txt"
  typed "/effort $2"; sleep 2; snap "$3-switched"
  put "$before"; echo "$3 settings restored: $(key)" >> "$out/settings.txt"; sleep 3
}
sleep 8; snap start
if grep -qi "trust" "$out/start.txt"; then tmux send-keys -t $t Down; sleep 1; tmux send-keys -t $t Enter; sleep 6; fi
switch "${MODEL:-claude-opus-5-6}" low case1
typed "Reply with just the word one."; sleep 25; snap turn1
switch "${MODEL2:-claude-sonnet-5-6}" medium case2
typed "Reply with just the word two."; sleep 25; snap turn2
python3 - "$work" "$out" <<'PY'
import glob, json, os, sys
work, out = sys.argv[1], sys.argv[2]
ps = [p for d in {work, os.path.realpath(work)} for p in glob.glob(os.path.expanduser("~/.claude/projects/" + d.replace("/", "-").replace(".", "-") + "/*.jsonl"))]
turns, users = [], []
for p in ps:
    for l in open(p):
        v = json.loads(l)
        if v.get("type") == "assistant" and v["message"].get("model") != "<synthetic>":
            turns.append((v["message"].get("model"), v.get("effort")))
        if v.get("type") == "user":
            c = v["message"].get("content")
            if isinstance(c, str): users.append(c[:90])
dialogs = {c: "Switch model?" in open(f"{out}/{c}-dialog.txt").read() for c in ("case1", "case2")}
print("user lines:", users)
print("turns (model, effort):", turns)
print(open(f"{out}/settings.txt").read())
first = {m: e for m, e in turns}
print("===RESULT===", json.dumps({"dialog": dialogs, "turns": turns,
      "empty_prompts": sum(1 for u in users if not u.strip())}))
PY
