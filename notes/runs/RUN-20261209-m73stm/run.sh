#!/bin/sh
# RUN-20261209-m73stm for EXP-20261209-m72qhj: Claude Code's permission modes, how the mode in
# force is known and how it changes. Written to this run's directory:
#   static.txt  the binary's names around permission modes and the request that sets one
#   live/       (a) a headless session as the node runs a spawned one (drive.py): default,
#               then acceptEdits, plan and bypassPermissions by control request, an edit tried
#               in each (steps.txt, stream.jsonl); (b) a terminal session (tmux): Shift+Tab
#               pressed, the screen's mode line and the next hook's permission_mode after
#               each press (tty.txt); the hooks' inputs of both (hooks.jsonl, hooks.txt)
# The throwaway directory is under `target/live-work-*`, which this machine's node ignores.
#
# Usage, from the repo root: notes/runs/RUN-20261209-m73stm/run.sh
# Needs: to run inside a Claude Code session under a hub token on this machine (its relay is
# the account, as in RUN-20261209-ks25n2), tmux, python3; a few Haiku requests are spent.
set -eu
cd "$(git rev-parse --show-toplevel)"
run=$PWD/notes/runs/RUN-20261209-m73stm
helpers="python3 -I $run/helpers.py"
mkdir -p "$run/live"
scratch=${TMPDIR:-/tmp}/modes-run.$$
mkdir -p "$scratch"
[ -n "${ANTHROPIC_UNIX_SOCKET:-}" ] || { echo "run this inside a session under a hub token" >&2; exit 1; }

real=$(readlink -f "$(command -v claude)")
launcher=""
while file -b "$real" | grep -q text; do
  launcher=$real
  next=$(grep -oE 'exec( -a "[^"]*")? "?/nix/store/[^" ]+' "$real" | tail -1 | grep -oE '/nix/store/[^" ]+' || true)
  [ -n "$next" ] || break
  real=$(readlink -f "$next")
done
{
  echo "claude: $(claude --version)"
  echo "binary: $real"
  echo
  strings -n 6 "$real" | grep -oiE '.{0,120}(set_permission_mode|permissionMode|acceptEdits|bypassPermissions|dontAsk|plan mode on|accept edits on|shift\+tab).{0,120}' | sort -u | head -200
} > "$run/static.txt"

work="$scratch/target/live-work-modes"
mkdir -p "$work"
( cd "$work" && git init -q && echo hi > README && git add . && git -c user.email=t@t -c user.name=t commit -qm init )
port_hooks=47831
$helpers hooks "$port_hooks" "$run/live/hooks.jsonl" > "$scratch/hooks.log" 2>&1 &
hooks_pid=$!
trap 'kill $hooks_pid 2>/dev/null; tmux kill-session -t modes 2>/dev/null; rm -rf "$scratch" "$run/settings.json"' EXIT
sleep 1
$helpers settings "$port_hooks" > "$run/settings.json"

# (a) headless
CLAUDE_CODE_OAUTH_TOKEN=saarthi-proxied ANTHROPIC_BASE_URL=http://api.anthropic.com SAARTHI_RUN=1 \
  python3 -I "$run/drive.py" "$launcher" "$work" "$run/live"

# (b) in a terminal: Shift+Tab, the mode line, and the mode the next hook reports (a short
# prompt submitted, then Escape before Claude answers much).
printf '#!/bin/sh\nexec env CLAUDE_CODE_OAUTH_TOKEN=saarthi-proxied ANTHROPIC_BASE_URL=http://api.anthropic.com SAARTHI_RUN=1 %s "$@"\n' "$launcher" > "$scratch/claude-tty"
chmod +x "$scratch/claude-tty"
tmux kill-session -t modes 2>/dev/null || true
tmux new-session -d -s modes -x 120 -y 30 -c "$work" "$scratch/claude-tty --model haiku --settings $run/settings.json; sleep 5"
sleep 8
if tmux capture-pane -p -t modes | grep -q "trust this folder"; then
  tmux send-keys -t modes Down; sleep 1; tmux send-keys -t modes Enter; sleep 3
fi
: > "$run/live/tty.txt"
for press in 0 1 2 3 4; do
  if [ "$press" -gt 0 ]; then
    tmux send-keys -t modes BTab
    sleep 2
  fi
  mode_line=$(tmux capture-pane -p -t modes | grep -E 'mode on|accept edits|bypass|plan|shift\+tab|auto' | tail -1 || true)
  before=$(wc -l < "$run/live/hooks.jsonl")
  tmux send-keys -t modes -l "Say ok."
  tmux send-keys -t modes Enter
  sleep 3
  tmux send-keys -t modes Escape
  sleep 2
  hook=$(tail -n +"$((before + 1))" "$run/live/hooks.jsonl" | python3 -I -c 'import json,sys
for l in sys.stdin:
    v=json.loads(l)
    if v.get("hook_event_name")=="UserPromptSubmit": print(v.get("permission_mode")); break' || true)
  echo "after $press Shift+Tab: mode line [$mode_line] · UserPromptSubmit permission_mode=$hook" >> "$run/live/tty.txt"
done
tmux send-keys -t modes -l "/exit"
tmux send-keys -t modes Enter
sleep 3

python3 -I -c '
import json, sys
for line in open(sys.argv[1]):
    v = json.loads(line)
    print(v.get("hook_event_name"), {k: v[k] for k in ("tool_name", "permission_mode") if k in v})
' "$run/live/hooks.jsonl" > "$run/live/hooks.txt" 2>/dev/null || true
echo "done: $run"
