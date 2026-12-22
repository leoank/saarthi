#!/usr/bin/env bash
# EXP-20261222-e14df0, RUN A: does the Models API (GET /v1/models) answer to an account's
# token through the hub's relay, and what does it list? For each of the hub's accounts
# (ACCOUNTS, default "mrclmb bodygram") a `saarthi run --claude-token` program asks the
# node's proxy socket, as a session under that account would; the hub puts the account's
# token on the request. Once with Claude Code's OAuth beta header, once without. Run from
# the repo root on a node's machine linked to the hub; costs no tokens. The answers go to
# the run's live/ (git-ignored); only ids, names and field names are printed.
set -euo pipefail
here=notes/runs/RUN-20261222-e1g04a
out=$PWD/$here/live; rm -rf "$out"; mkdir -p "$out"
for acct in ${ACCOUNTS:-mrclmb bodygram}; do
  inner=$out/inner-$acct.sh
  cat >"$inner" <<IN
#!/usr/bin/env bash
for beta in oauth none; do
  h=(-H "anthropic-version: 2023-06-01")
  [ "\$beta" = oauth ] && h+=(-H "anthropic-beta: oauth-2025-04-20")
  curl -sS --unix-socket "\$ANTHROPIC_UNIX_SOCKET" "\${h[@]}" -o "$out/models-$acct-\$beta.json" \
    -w "%{http_code}\n" "http://localhost/v1/models?limit=100" > "$out/status-$acct-\$beta.txt" 2>&1 || true
done
IN
  chmod +x "$inner"
  env -u SAARTHI_RUN saarthi run --claude-token "$acct" --command "$inner" </dev/null >/dev/null 2>"$out/run-$acct.err" || true
done
python3 - "$out" ${ACCOUNTS:-mrclmb bodygram} <<'PY'
import json, sys, os
out, accts = sys.argv[1], sys.argv[2:]
res = {}
for a in accts:
    for beta in ("oauth", "none"):
        st = open(f"{out}/status-{a}-{beta}.txt").read().strip() if os.path.exists(f"{out}/status-{a}-{beta}.txt") else "no answer"
        try: body = json.load(open(f"{out}/models-{a}-{beta}.json"))
        except Exception: body = None
        data = (body or {}).get("data") or []
        print(f"{a} beta={beta}: HTTP {st}, {len(data)} models, has_more={(body or {}).get('has_more')}")
        if body and not data: print("  answer:", json.dumps(body)[:300])
        for m in data:
            caps = m.get("capabilities") or {}
            eff = (caps.get("effort") or {})
            levels = [k for k, v in eff.items() if isinstance(v, dict) and v.get("supported")] if isinstance(eff, dict) else eff
            print(f"  {m.get('id'):28} {m.get('display_name')!s:22} created={m.get('created_at')} in={m.get('max_input_tokens')} out={m.get('max_tokens')} effort={levels}")
        if data:
            print("  model fields:", sorted(data[0].keys()), "capability fields:", sorted((data[0].get("capabilities") or {}).keys()))
        res[f"{a}/{beta}"] = {"status": st, "models": len(data),
                              "has_5_6": sorted(m["id"] for m in data if "5-6" in m.get("id", ""))}
print("===RESULT===", json.dumps(res))
PY
