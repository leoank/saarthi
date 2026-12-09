#!/bin/sh
# RUN-20261209-ks25n2 for EXP-20261209-krtvaq: where Claude Code's suggested next prompt comes
# from. Written to this run's directory:
#   static.txt  what the Claude Code binary this machine runs says of the feature, and what
#               its launchers set in the environment
#   keys.txt    whether this machine's transcripts carry anything suggestion-shaped (key
#               names and counts only, never content)
#   live/       one short turn in a throwaway repository, its API requests through a logging
#               proxy (proxy.py) in front of the node's relay: (a) headless as the node runs a
#               spawned session, with --prompt-suggestions, as installed and with nixpkgs'
#               DISABLE_NON_ESSENTIAL_MODEL_CALLS=1 cleared: the messages it writes; (b) in a
#               terminal (tmux): the screens, the hooks' inputs, the files changed under
#               ~/.claude. Then the sessions' transcripts' line types.
# The throwaway directory is under a `target/live-work-*` path, which this machine's node
# ignores (--ignore-cwd): the sessions are not listed on the hub, only their API requests
# relayed. Helpers in helpers.py.
#
# Usage, from the repo root: notes/runs/RUN-20261209-ks25n2/run.sh
# Needs: to run inside a Claude Code session under a hub token on this machine (its relay is
# the account), tmux, python3; a few Haiku requests are spent.
set -eu
cd "$(git rev-parse --show-toplevel)"
run=$PWD/notes/runs/RUN-20261209-ks25n2
helpers="python3 -I $run/helpers.py"
mkdir -p "$run/live"
scratch=${TMPDIR:-/tmp}/suggest-run.$$
mkdir -p "$scratch"

# 1. The binary. `claude` is a chain of launcher scripts (home-manager's, the harness's,
# nixpkgs' wrapper): follow each one's last `exec` of an absolute path until a binary.
real=$(readlink -f "$(command -v claude)")
launchers=""
launcher=""
while file -b "$real" | grep -q text; do
  launchers="$launchers $real"
  launcher=$real
  next=$(grep -oE 'exec( -a "[^"]*")? "?/nix/store/[^" ]+' "$real" | tail -1 | grep -oE '/nix/store/[^" ]+' || true)
  [ -n "$next" ] || break
  real=$(readlink -f "$next")
done
{
  echo "claude: $(claude --version)"
  echo "binary: $real"
  echo "launchers:$launchers"
  echo "what they export:"
  for f in $launchers; do grep -E '^export ' "$f" | sed 's/^/  /' || true; done
  echo
  echo "the feature's names in the binary, each with 120 characters either side:"
  strings -n 6 "$real" | grep -oiE '.{0,120}(prompt.?suggest|PROMPT_SUGGEST|suggestion.?(enabled|model|prompt)).{0,120}' | sort -u | head -150
} > "$run/static.txt"

# 2. This machine's transcripts.
$helpers keys "$HOME/.claude/projects" > "$run/keys.txt"

# 3. Live.
work="$scratch/target/live-work-suggest"
mkdir -p "$work"
( cd "$work" && git init -q && printf 'def total(xs):\n    return 0\n' > calc.py && git add . && git -c user.email=t@t -c user.name=t commit -qm init )
port_hooks=47811
proxy_sock="$scratch/log.sock"
$helpers hooks "$port_hooks" "$run/live/hooks.jsonl" > "$scratch/hooks.log" 2>&1 &
hooks_pid=$!
python3 -I "$run/proxy.py" "$proxy_sock" "$scratch/upstream" "$run/live/requests.jsonl" > "$scratch/proxy.log" 2>&1 &
proxy_pid=$!
trap 'kill $hooks_pid $proxy_pid 2>/dev/null; tmux kill-session -t suggest 2>/dev/null; rm -rf "$scratch"' EXIT
sleep 1
$helpers settings "$port_hooks" > "$scratch/settings.json"

# The account: this script runs inside a session under a hub token (ADR-0051), whose node
# relays its API requests through $ANTHROPIC_UNIX_SOCKET with the hub's token in place of the
# placeholder; each turn here uses that relay, behind the logging proxy. (`saarthi run` from
# inside such a session leaves the turn not logged in on this machine, which has no login of
# its own: the first attempts of this run.)
[ -n "${ANTHROPIC_UNIX_SOCKET:-}" ] || { echo "run this inside a session under a hub token" >&2; exit 1; }
printf %s "$ANTHROPIC_UNIX_SOCKET" > "$scratch/upstream"
relay() { # the environment of a turn: the placeholder token and the logging proxy's socket
  env CLAUDE_CODE_OAUTH_TOKEN=saarthi-proxied ANTHROPIC_UNIX_SOCKET="$proxy_sock" ANTHROPIC_BASE_URL=http://api.anthropic.com SAARTHI_RUN=1 "$@"
}
ask='{"type":"user","message":{"role":"user","content":"Make total in calc.py return the sum of xs. Change nothing else."}}'

# (a) Headless, as the node runs a spawned session (spawner.rs): stream-json in and out, with
# --prompt-suggestions; stdin held open 60 s after the prompt so a suggestion can follow the
# turn. As installed (nixpkgs' launcher sets DISABLE_NON_ESSENTIAL_MODEL_CALLS=1), then with
# it cleared.
headless() { # $1 label, $2 the variable's value or "unset-by-launcher"
  label=$1
  ( cd "$work" && git checkout -q calc.py )
  echo "=== headless $label" >> "$run/live/requests.jsonl"
  if [ "$2" = forced ]; then
    ( printf '%s\n' "$ask"; sleep 60 ) | ( cd "$work" && relay env DISABLE_NON_ESSENTIAL_MODEL_CALLS= CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1 "$launcher" -p --input-format stream-json --output-format stream-json --verbose \
        --prompt-suggestions --model haiku --permission-mode acceptEdits ) > "$scratch/$label.out" 2> "$run/live/headless-$label.err" || true
  elif [ "$2" = installed ]; then
    ( printf '%s\n' "$ask"; sleep 60 ) | ( cd "$work" && relay "$launcher" -p --input-format stream-json --output-format stream-json --verbose \
        --prompt-suggestions --model haiku --permission-mode acceptEdits ) > "$scratch/$label.out" 2> "$run/live/headless-$label.err" || true
  else
    ( printf '%s\n' "$ask"; sleep 60 ) | ( cd "$work" && relay env DISABLE_NON_ESSENTIAL_MODEL_CALLS= "$launcher" -p --input-format stream-json --output-format stream-json --verbose \
        --prompt-suggestions --model haiku --permission-mode acceptEdits ) > "$scratch/$label.out" 2> "$run/live/headless-$label.err" || true
  fi
  # the messages' types in order, and every prompt_suggestion whole
  python3 -I -c '
import json, sys
types = []
for line in open(sys.argv[1], errors="replace"):
    try:
        m = json.loads(line)
    except ValueError:
        continue
    t = m.get("type", "?") + ("/" + m["subtype"] if m.get("subtype") else "")
    types.append(t)
    if "suggest" in json.dumps(m).lower() and m.get("type") not in ("assistant", "user"):
        print("SUGGESTION-SHAPED:", json.dumps(m)[:2000])
print("types:", " ".join(types))
' "$scratch/$label.out" > "$run/live/headless-$label.txt"
}
headless installed installed
headless enabled cleared
# and with the feature's own switch, which the binary lists beside the other opt-in ones
headless forced forced

# (b) Interactive, in a terminal: does a suggestion show, and does anything of it reach the
# hooks or files under ~/.claude.
printf '#!/bin/sh\nexec env DISABLE_NON_ESSENTIAL_MODEL_CALLS= CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=1 CLAUDE_CODE_OAUTH_TOKEN=saarthi-proxied ANTHROPIC_UNIX_SOCKET=%s ANTHROPIC_BASE_URL=http://api.anthropic.com SAARTHI_RUN=1 %s "$@"\n' \
  "$proxy_sock" "$launcher" > "$scratch/claude-tty"
chmod +x "$scratch/claude-tty"
( cd "$work" && git checkout -q calc.py )
echo "=== interactive" >> "$run/live/requests.jsonl"
touch "$scratch/marker"
tmux kill-session -t suggest 2>/dev/null || true
tmux new-session -d -s suggest -x 120 -y 40 -c "$work" "$scratch/claude-tty --model haiku --settings $scratch/settings.json; sleep 5"
sleep 8
tmux capture-pane -p -t suggest > "$run/live/tty-screen-start.txt"
if grep -q "trust this folder" "$run/live/tty-screen-start.txt"; then
  tmux send-keys -t suggest Down; sleep 1; tmux send-keys -t suggest Enter; sleep 3
fi
tmux send-keys -t suggest -l "Make total in calc.py return the sum of xs. Change nothing else."
sleep 1
tmux send-keys -t suggest Enter
i=0
while [ $i -lt 18 ]; do # 90 s, a screen every 5 s; an edit is allowed when asked
  sleep 5
  i=$((i + 1))
  tmux capture-pane -p -t suggest > "$run/live/tty-screen-$i.txt"
  if grep -qE "Do you want to (make this edit|proceed)" "$run/live/tty-screen-$i.txt"; then
    tmux send-keys -t suggest Enter
  fi
done
tmux capture-pane -p -t suggest > "$run/live/tty-screen-last.txt"
find "$HOME/.claude" -newer "$scratch/marker" -type f 2>/dev/null | sed "s|$HOME|~|" | sort > "$run/live/tty-files-changed.txt"
tmux send-keys -t suggest -l "/exit"
tmux send-keys -t suggest Enter
sleep 3

$helpers transcripts "$HOME/.claude/projects" "$work" > "$run/live/transcripts.txt"
echo "done: $run"
