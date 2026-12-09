#!/bin/sh
# RUN-20261209-m72rrd for EXP-20261209-m72qv9: Claude Code's background shells, and what a
# node can see and do of them. Written to this run's directory:
#   static.txt   the binary's names around background shells, and the SDK control requests
#                it names that could list, read or stop them (subtypes.txt)
#   keys.txt     this machine's transcripts: background Bash calls, the tools that read or
#                stop them, task notifications (shapes and counts only)
#   live/        a headless session as the node runs a spawned one (drive.py): a background
#                command started, read, the control requests tried, stopped; its stream, its
#                transcript's lines (record.txt) and its hooks' inputs (hooks.jsonl)
# The throwaway directory is under `target/live-work-*`, which this machine's node ignores.
#
# Usage, from the repo root: notes/runs/RUN-20261209-m72rrd/run.sh
# Needs: to run inside a Claude Code session under a hub token on this machine (its relay is
# the account, as in RUN-20261209-ks25n2), python3; a few Haiku requests are spent.
set -eu
cd "$(git rev-parse --show-toplevel)"
run=$PWD/notes/runs/RUN-20261209-m72rrd
helpers="python3 -I $run/helpers.py"
mkdir -p "$run/live"
scratch=${TMPDIR:-/tmp}/bgshell-run.$$
mkdir -p "$scratch"
[ -n "${ANTHROPIC_UNIX_SOCKET:-}" ] || { echo "run this inside a session under a hub token" >&2; exit 1; }

# The Claude Code binary and nixpkgs' launcher of it, through the launcher scripts.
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
  strings -n 6 "$real" | grep -oiE '.{0,120}(run_in_background|BashOutput|KillShell|KillBash|TaskOutput|TaskStop|backgroundTaskId|background_task|bash_id|shell_id|backgroundTasks|stop_task|list_tasks).{0,120}' | sort -u | head -200
} > "$run/static.txt"
# control-request subtypes the binary names around tasks, shells and background work
strings -n 6 "$real" | grep -oE '\b(get|list|stop|kill|read)_(background_)?(task|tasks|shell|shells|bash|bashes|background_tasks)(_[a-z]+)?\b' | sort -u > "$run/subtypes.txt" || true

# This machine's transcripts: background calls and what follows them.
python3 -I - "$HOME/.claude/projects" > "$run/keys.txt" <<'EOF'
import collections, json, os, sys
tools = collections.Counter(); results = collections.Counter(); notes = 0; bg = 0; lines = 0
for d, _, files in os.walk(sys.argv[1]):
    for f in files:
        if not f.endswith(".jsonl"):
            continue
        for line in open(os.path.join(d, f), errors="replace"):
            lines += 1
            if "task-notification" in line:
                notes += 1
            try:
                v = json.loads(line)
            except ValueError:
                continue
            msg = v.get("message") if isinstance(v.get("message"), dict) else {}
            content = msg.get("content") if isinstance(msg.get("content"), list) else []
            for b in content:
                if b.get("type") == "tool_use":
                    inp = b.get("input") or {}
                    if inp.get("run_in_background"):
                        bg += 1
                        tools[b.get("name") + " (run_in_background)"] += 1
                    elif any(w in b.get("name", "") for w in ("Output", "Kill", "Stop", "Task")):
                        tools[b.get("name")] += 1
            r = v.get("toolUseResult")
            if isinstance(r, dict) and any(k in r for k in ("backgroundTaskId", "shellId", "bash_id", "task_id")):
                results[" ".join(sorted(r.keys()))] += 1
print(f"transcript lines read: {lines}")
print(f"background calls: {bg}; lines with a task notification: {notes}")
print("tools around background work:")
for k, n in tools.most_common(30):
    print(f"  {n}\t{k}")
print("toolUseResult shapes that name a background id:")
for k, n in results.most_common(10):
    print(f"  {n}\t{k}")
EOF

# Live, headless.
work="$scratch/target/live-work-bgshell"
mkdir -p "$work"
( cd "$work" && git init -q && echo hi > README && git add . && git -c user.email=t@t -c user.name=t commit -qm init )
port_hooks=47821
$helpers hooks "$port_hooks" "$run/live/hooks.jsonl" > "$scratch/hooks.log" 2>&1 &
hooks_pid=$!
trap 'kill $hooks_pid 2>/dev/null; rm -rf "$scratch"' EXIT
sleep 1
$helpers settings "$port_hooks" > "$run/live/../settings.json"
CLAUDE_CODE_OAUTH_TOKEN=saarthi-proxied ANTHROPIC_BASE_URL=http://api.anthropic.com SAARTHI_RUN=1 \
  python3 -I "$run/drive.py" "$launcher" "$work" "$run/live" "$run/subtypes.txt"
rm -f "$run/settings.json"
$helpers record "$HOME/.claude/projects" "$work" > "$run/live/record.txt"
python3 -I -c '
import json, sys
for line in open(sys.argv[1]):
    v = json.loads(line)
    keys = sorted(k for k in v if k not in ("session_id", "transcript_path", "cwd"))
    extra = {k: v[k] for k in ("tool_name", "permission_mode") if k in v}
    print(v.get("hook_event_name"), extra, keys)
' "$run/live/hooks.jsonl" > "$run/live/hooks.txt" 2>/dev/null || true
echo "done: $run"
