#!/usr/bin/env bash
# EXP-20261216-qbhtsh: drive Claude Code's AskUserQuestion dialog by keys under saarthi run,
# a screen after each step, and read the answer from the transcript. One round per call:
# ROUND=explore|full|own. Run from the repo root on a node's machine linked to a hub with the
# Claude token ACCOUNT (default mrclmb); costs one haiku turn or two. Output under live/.
set -euo pipefail
here=notes/runs/RUN-20261216-qbjfq6
round=${ROUND:-explore}
out=$here/live/$round; rm -rf "$out"; mkdir -p "$out"
work=$(mktemp -d); cd "$work"
prompt='Use the AskUserQuestion tool now, once, to ask me exactly two questions: first "Pick a fruit" (single choice; options Apple, Banana, Cherry), second "Pick colours" (multiple choice; options Red, Green, Blue). After I answer, reply with exactly what I picked and stop.'
# Keys, as the wrapper would type them, per round.
case $round in
  explore) keys='[{"dump":"opened"},{"send":"2"},{"dump":"after 2"},{"send":"1"},{"dump":"after 1"},{"send":"3"},{"dump":"after 3"},{"send":"\u001b[C"},{"dump":"after right"},{"send":"\r"},{"dump":"after enter"}]';;
  *) keys=${KEYS:?KEYS for this round};;
esac
steps=$(python3 -c '
import json,sys
pre=[{"wait":"trust|for shortcuts|Try \"","timeout":60},{"sleep":2},{"send":"\u001b[B"},{"sleep":1},{"send":"\r"},{"wait":"for shortcuts|Try \"|bypass|auto mode|\u276f","timeout":30},{"sleep":3},{"send":sys.argv[1]},{"sleep":1},{"send":"\r"},{"wait":"to navigate","timeout":120},{"sleep":2}]
post=[{"wait":"You picked|picked","timeout":60},{"sleep":5},{"dump":"end"},{"send":"\u0003"},{"sleep":1},{"send":"\u0003"},{"sleep":2}]
print(json.dumps(pre+json.loads(sys.argv[2])+post))' "$prompt" "$keys")
# A Python with pyte, from nixpkgs, renders the screens.
nix shell --impure --expr '(builtins.getFlake "nixpkgs").legacyPackages.${builtins.currentSystem}.python3.withPackages (p: [p.pyte])' \
  -c python3 "$OLDPWD/$here/drive.py" "$OLDPWD/$out/screens.txt" "$steps" -- env -u SAARTHI_RUN saarthi run --claude-token "${ACCOUNT:-mrclmb}" -- --model haiku || true
cd "$OLDPWD"
# The session's transcript: the newest under this scratch directory's project.
proj=$(echo "$work" | sed 's#[/.]#-#g')
tr=$(ls -t "$HOME"/.claude/projects/*"${proj#-}"*/*.jsonl 2>/dev/null | head -1)
python3 - "$tr" <<'PY' | tee "$out/answer.txt"
import json, sys
for l in open(sys.argv[1]):
    v = json.loads(l); c = (v.get("message") or {}).get("content")
    if isinstance(c, list):
        for b in c:
            if b.get("type") == "tool_result":
                t = b.get("content"); t = t if isinstance(t, str) else json.dumps(t)
                print("tool_result:", t[:400])
            if b.get("type") == "tool_use" and b.get("name") == "AskUserQuestion":
                print("asked:", json.dumps(b["input"])[:300])
PY
