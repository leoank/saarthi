#!/usr/bin/env python3
"""bodies.py <v1 db>: what of a PreToolUse or PostToolUse body the transcript's lines hold too, and what a health
retention keeps. Counts and sizes by key; no value is printed."""
import collections, json, sqlite3, sys

db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
q = lambda s, *a: db.execute(s, a)
mb = lambda n: f"{n / 1e6:.1f} MB"
size = lambda v: len(json.dumps(v, ensure_ascii=False).encode())
C = lambda: collections.defaultdict(lambda: [0, 0])
bytes_of, input_, response, only, unlike = C(), C(), C(), C(), C()


def add(t, k, v):
    t[k][0] += 1
    t[k][1] += v


for node, sid in q("SELECT DISTINCT node_id, session_id FROM events WHERE source='EVENT_SOURCE_HOOK' AND kind IN ('PreToolUse','PostToolUse')").fetchall():
    uses, results, texts = {}, {}, {}
    for kind, p in q("SELECT kind, payload FROM events WHERE node_id=? AND session_id=? AND source='EVENT_SOURCE_TRANSCRIPT' AND kind IN ('user','assistant')", node, sid):
        d = json.loads(p)
        c = (d.get("message") or {}).get("content")
        for b in c if isinstance(c, list) else []:
            if b.get("type") == "tool_use":
                uses[b["id"]] = b.get("input")
            elif b.get("type") == "tool_result":
                results[b["tool_use_id"]] = d.get("toolUseResult")
                texts[b["tool_use_id"]] = b.get("content")
    for kind, p in q("SELECT kind, payload FROM events WHERE node_id=? AND session_id=? AND source='EVENT_SOURCE_HOOK' AND kind IN ('PreToolUse','PostToolUse')", node, sid):
        d = json.loads(p)
        i, tool = d.get("tool_use_id"), d.get("tool_name", "")
        tool = "an MCP tool" if tool.startswith("mcp__") else tool
        for k, v in d.items():
            add(bytes_of, (kind, k), size(v))
        n = size(d.get("tool_input"))
        add(input_, (kind, "no line of the call" if i not in uses else "the line's input" if uses[i] == d.get("tool_input") else "another input than the line's"), n)
        if kind != "PostToolUse":
            continue
        r, n = d.get("tool_response"), size(d.get("tool_response"))
        if i not in results:
            how = "no line of the result"
        elif results[i] == r:
            how = "the line's toolUseResult"
        elif results[i] is None:
            how = "the line has only the result's text"
        elif isinstance(results[i], dict) and isinstance(r, dict):
            how = "another toolUseResult"
            for k in r.keys() | results[i].keys():
                if r.get(k) != results[i].get(k):
                    add(unlike, (tool, k, "only the hook" if k not in results[i] else "only the line" if k not in r else "both, unlike"), size(r.get(k)))
        else:
            how = "another toolUseResult"
        add(response, how, n)
        if how != "the line's toolUseResult":
            add(only, (how, tool), n)


def show(title, t, n=40):
    print("==", title)
    for k, (c, b) in sorted(t.items(), key=lambda x: -x[1][1])[:n]:
        print(f"  {k if isinstance(k, str) else ', '.join(map(str, k))}: {c}, {mb(b)}")


show("bytes by key", bytes_of)
show("tool_input against the call's line", input_)
show("tool_response against the result's line", response)
show("the responses the lines do not hold as they are, by tool", only, 25)
show("the keys in which they differ", unlike, 25)
last = q("SELECT max(time_ms) FROM health").fetchone()[0]
total = q("SELECT count(*) FROM health").fetchone()[0]
print("== health rows kept, of", total)
for days in (1, 2, 7, 14, 30):
    n = q("SELECT count(*) FROM health WHERE time_ms >= ?", last - days * 86400000).fetchone()[0]
    print(f"  the last {days} days: {n}, {100 * n / total:.0f}%")
print("  samples a day by node:", sorted(n for (n,) in q("SELECT count(DISTINCT time_ms) FROM health WHERE time_ms >= ? GROUP BY node_id", last - 86400000)))
