#!/usr/bin/env bash
# EXP-20261216-jz81e0: one short Claude Code turn through a logging forwarder; compares the
# answers' message ids with the transcript's. Run from the repo root on a node's machine linked to a
# hub with a Claude token (ACCOUNT, default mrclmb). Costs one haiku turn on it. Logs metadata only, under the run's live/.
set -euo pipefail
here=notes/runs/RUN-20261216-jzaz7e
out=$here/live; rm -rf "$out"; mkdir -p "$out"
port=${PORT:-18765}
# Through the hub's relay, as a session under one of its accounts goes: `saarthi run` gives
# the program a node proxy's socket; the forwarder sits between Claude Code and it.
inner=$PWD/$out/inner.sh
cat >"$inner" <<IN
#!/usr/bin/env bash
set -e
UPSTREAM_SOCKET="\$ANTHROPIC_UNIX_SOCKET" python3 "$PWD/$here/forward.py" $port "$PWD/$out/answers.jsonl" &
fwd=\$!
sleep 1
cd "\$(mktemp -d)"
env -u ANTHROPIC_UNIX_SOCKET ANTHROPIC_BASE_URL=http://127.0.0.1:$port claude -p --model haiku --output-format json "Reply with the single word: hi" </dev/null >"$PWD/$out/reply.json" || true
kill \$fwd
IN
chmod +x "$inner"
env -u SAARTHI_RUN saarthi run --claude-token "${ACCOUNT:-mrclmb}" --command "$inner" </dev/null >/dev/null 2>"$out/run.err" || true
sid=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["session_id"])' "$out/reply.json")
tr=$(find "$HOME/.claude/projects" -name "$sid.jsonl" | head -1)
python3 - "$out/answers.jsonl" "$tr" <<'PY'
import json, sys
answers = [json.loads(l) for l in open(sys.argv[1])]
ids = {m["id"] for a in answers for m in (a["messages"] or []) if m.get("id")}
seen = set()
for l in open(sys.argv[2]):
    try: v = json.loads(l)
    except Exception: continue
    i = (v.get("message") or {}).get("id")
    if v.get("type") == "assistant" and i: seen.add(i)
for a in answers:
    print(f'{a["path"]} stream={a["stream"]} status={a["status"]} type={a["content_type"]} encoding={a["content_encoding"] or "none"} accept={a["accept_encoding"]} readable={a["readable"]} messages={[(m["event"], m.get("id"), m.get("usage")) for m in (a["messages"] or [])]}')
print(f"transcript ids={sorted(seen)} relay ids={sorted(ids)} all transcript ids seen at the relay={seen <= ids}")
print("===RESULT===", json.dumps({"answers": len(answers), "with_id": len(ids), "transcript_ids": len(seen), "matched": len(seen & ids), "compressed": sum(1 for a in answers if a["content_encoding"])}))
PY
