#!/usr/bin/env python3
"""table.py <dir of case.py's files> <out dir>: cases.jsonl with a line for each case, and table.txt, what came of each."""
import glob, json, sys

cases = [json.load(open(f)) for f in sorted(glob.glob(f"{sys.argv[1]}/*.json"))]
open(f"{sys.argv[2]}/cases.jsonl", "w").writelines(json.dumps(c, ensure_ascii=False) + "\n" for c in cases)
rows = []
for c in cases:
    cut = lambda s: (s or "").replace(c["words"], "<OUR WORDS>")
    whose = c["place"] == "agent"
    line = next((l for l in c["lines"] if l.get("isApiErrorMessage") and l["agent"] == whose), {})
    failure = next((h for h in c["hooks"] if h["name"] == "StopFailure"), None)
    result = next((m for m in c["stream"] if m["type"] == "result"), {})
    told = next((a["told"] for a in c["asked"] if a["kind"] == "main" and "told" in a and "API" in a["told"]), "")
    refused = [a["t"] for a in c["asked"] if a.get("refused") and a["kind"] in ("main", "agent")]
    rows.append("\n".join([
        f"{c['way']:13} {c['place']:6} {c['mode']:9}{' ' + json.dumps(c['options']) if c['options'] else ''} "
        f"{'ended' if c['ended'] else 'NOT ENDED'} after {c['tries']} tries, {c['seconds']} s; next prompt {'goes through' if c.get('second goes through') else 'DOES NOT GO THROUGH'}"
        f"{', after an escape it does' if c.get('second after an escape') else ''}",
        f"    line     {cut(line.get('text'))!r} error={line.get('error')} type={line.get('apiErrorType')}",
        f"    hook     {'StopFailure ' + str(failure.get('error')) + (' of the agent' if failure.get('agent_id') else '') if failure else 'no StopFailure'}"
        + (f"; result is_error={result.get('is_error')} {cut(result.get('result'))!r}" if result else ""),
        *([f"    main     is told {cut(told[max(0, told.find('erminated') - 60):])[:330]!r}"] if whose else []),
        *([f"    tries at {[round(t - refused[0], 1) for t in refused]}"] if len(refused) > 1 else []),
    ]))
rows += ["", f"{len(cases)} cases. Every request had the dummy and no other key: {all(c['all with the dummy'] for c in cases)}. "
         f"The login's file and the settings as before: {all(all(c['files as before'].values()) for c in cases)}. "
         f"Tried elsewhere, and refused: {sorted({h for c in cases for h in c['elsewhere']})}. Asked of the keychain, and not answered: {sorted({k for c in cases for k in c['keychain']})}."]
open(f"{sys.argv[2]}/table.txt", "w").write("\n".join(rows) + "\n")
print("\n".join(rows))
