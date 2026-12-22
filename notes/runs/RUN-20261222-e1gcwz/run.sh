#!/usr/bin/env bash
# EXP-20261222-e14df0, RUN B: what the installed Claude Code knows of the new models and
# whether it takes their full ids: `list_models`, the `opus` alias's model, `set_model` to
# claude-opus-5-6 in a stream-json session, and `claude -p --model claude-sonnet-5-6`.
# Runs under the hub's account ACCOUNT (default mrclmb) through `saarthi run`, as the
# machine's own login has expired; costs three one-word turns. Output in the run's live/.
set -euo pipefail
here=notes/runs/RUN-20261222-e1gcwz
out=$PWD/$here/live; rm -rf "$out"; mkdir -p "$out"
claude --version > "$out/claude-version.txt"
inner=$out/inner.sh
cat >"$inner" <<IN
#!/usr/bin/env bash
python3 "$PWD/$here/probe.py" "${OPUS:-claude-opus-5-6}" "${SONNET:-claude-sonnet-5-6}" > "$out/probe.json" 2> "$out/probe.err"
IN
chmod +x "$inner"
env -u SAARTHI_RUN saarthi run --claude-token "${ACCOUNT:-mrclmb}" --command "$inner" </dev/null >/dev/null 2>"$out/run.err" || true
cat "$out/claude-version.txt" "$out/probe.json"
python3 - "$out/probe.json" <<'PY'
import json, sys
o = json.load(open(sys.argv[1]))
ids = [m["resolvedModel"] for m in o["list_models"]]
print("===RESULT===", json.dumps({
  "list_models_has_5_6": [i for i in ids if i and "5-6" in i],
  "alias_opus_model": o["alias_turn"][0][-1] if o["alias_turn"][0] else None,
  "set_model_full_id": o["set_model_full_id"].get("subtype"),
  "full_id_turn_model": o["full_id_turn"][0][-1] if o["full_id_turn"][0] else None,
  "cli_full_id_models": o["cli_full_id"].get("models")}))
PY
