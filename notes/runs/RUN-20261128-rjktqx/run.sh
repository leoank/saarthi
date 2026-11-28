#!/usr/bin/env bash
# EXP-20261128-rjdjkt: which hooks fire, and with what, when a session compacts by /compact.
# Runs Claude Code headless in a temporary directory with only this script's hooks
# (--setting-sources local --settings), so the user's own hooks and saarthi node see
# nothing. Writes hooks.jsonl, transcript-lines.txt and turns.txt beside this script.
# Needs `claude` logged in; costs three short turns and one compaction.
set -euo pipefail
out="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d /tmp/compact-probe.XXXX)"
trap 'rm -rf "$work"' EXIT
log="$work/hooks.jsonl"
hook="cat >> $log; echo >> $log"
events=(UserPromptSubmit PreCompact PostCompact SessionStart Stop SessionEnd)
settings="$work/settings.json"
python3 - "$settings" "$hook" "${events[@]}" <<'PY'
import json, sys
path, cmd, *events = sys.argv[1:]
hooks = {e: [{"hooks": [{"type": "command", "command": cmd}]}] for e in events}
json.dump({"hooks": hooks}, open(path, "w"))
PY
sid="$(python3 -c 'import uuid; print(uuid.uuid4())')"
cd "$work"
run() { claude -p --setting-sources local --settings "$settings" --model haiku "$@"; }
{
  echo "== turn 1"; run --session-id "$sid" "Reply with exactly: ALPHA"
  echo "== turn 2 (/compact)"; run --resume "$sid" "/compact"
  echo "== turn 3"; run --resume "$sid" "Reply with exactly: BETA"
} > "$out/turns.txt" 2>&1
python3 - "$log" > "$out/hooks.jsonl" <<'PY'
import json, sys
for line in open(sys.argv[1]):
    line = line.strip()
    if not line:
        continue
    d = json.loads(line)
    keep = {k: d.get(k) for k in ("hook_event_name", "source", "trigger", "prompt", "last_assistant_message", "stop_hook_active", "reason")}
    if isinstance(keep.get("last_assistant_message"), str):
        keep["last_assistant_message"] = keep["last_assistant_message"][:200]
    print(json.dumps({k: v for k, v in keep.items() if v is not None}))
PY
transcript="$(ls ~/.claude/projects/*/"$sid".jsonl | head -1)"
python3 - "$transcript" > "$out/transcript-lines.txt" <<'PY'
import json, sys
for line in open(sys.argv[1]):
    d = json.loads(line)
    m = d.get("message") if isinstance(d.get("message"), dict) else {}
    c = m.get("content")
    text = c if isinstance(c, str) else " ".join(b.get("text", "") for b in (c or []) if isinstance(b, dict) and b.get("type") == "text")
    marks = {k: d[k] for k in ("subtype", "isMeta", "isCompactSummary", "isVisibleInTranscriptOnly") if k in d}
    print(d.get("type"), m.get("role", ""), json.dumps(marks), repr(text[:100]))
PY
rm -f "$transcript"
echo "===RESULT=== $(python3 -c 'import json,sys; ev=[json.loads(l)["hook_event_name"] for l in open(sys.argv[1])]; print(json.dumps({"hooks": ev}))' "$out/hooks.jsonl")"
