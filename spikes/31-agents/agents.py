#!/usr/bin/env python3
"""EXP-20261225-8eskt4, run 1, second half: the agents themselves. As shapes.py: counts and names of fields alone."""
import collections, glob, json, os, re

ROOT = os.environ.get("PROJECTS", os.path.expanduser("~/.claude/projects"))
C = collections.Counter
CALLS = ("Agent", "Task", "SendMessage", "TaskStop", "SubagentHandback", "ListAgents", "TaskOutput", "TaskCreate")
show = lambda title, counts, n=40: print(f"\n== {title}\n" + "\n".join(f"{v:7} {k if not isinstance(k, tuple) else ' | '.join(map(str, k))}" for k, v in sorted(counts.items(), key=lambda x: (-x[1], str(x[0])))[:n]))
text = lambda c: c if isinstance(c, str) else "\n\n".join(b.get("text", "") for b in c if isinstance(b, dict)) if isinstance(c, list) else ""


def lines(path):
    out = []
    for raw in open(path, errors="replace"):
        try:
            out.append(json.loads(raw))
        except ValueError:
            pass
    return out


def shape(v):
    return type(v).__name__ if not isinstance(v, dict) else "{" + ",".join(sorted(v)) + "}"


meta, joined, inputs, results, status, back, parents, depth, ends, names, sends, sendres, hb = (C() for _ in range(13))
stopin, stopres, tail, limit, reuse, order, models, types, starts, metavals, first = (C() for _ in range(11))
strange = C()
for path in glob.glob(f"{ROOT}/*/*.jsonl"):
    base = path[:-6]
    files = {re.sub(r"^agent-", "", os.path.basename(f)[:-6]): f for f in glob.glob(f"{base}/subagents/**/*.jsonl", recursive=True)}
    texts = {None: lines(path), **{a: lines(f) for a, f in files.items()}}
    calls, res = {}, {}
    for who, L in texts.items():
        for i, d in enumerate(L):
            m = (d.get("message") or {}).get("content")
            for b in m if isinstance(m, list) else []:
                if not isinstance(b, dict):
                    continue
                if b.get("type") == "tool_use" and b.get("name") in CALLS:
                    calls[b["id"]] = (who, i, b["name"], b.get("input") or {}, d.get("version"))
                if b.get("type") == "tool_result":
                    res[b.get("tool_use_id")] = (who, i, d.get("toolUseResult"), b, d)
    started = {}
    for cid, (who, i, name, inp, ver) in calls.items():
        r = res.get(cid)
        side = "main" if who is None else "sub"
        if name in ("Agent", "Task"):
            inputs[(name, ",".join(sorted(inp)), f"background={inp.get('run_in_background')}")] += 1
            out = r[2] if r else None
            results[(shape(out) if not isinstance(out, dict) else ",".join(sorted(out)))] += 1
            st = out.get("status") if isinstance(out, dict) else "no result" if r is None else "error" if r[3].get("is_error") else "text"
            status[(side, st, f"isAsync={out.get('isAsync') if isinstance(out, dict) else ''}")] += 1
            aid = out.get("agentId") if isinstance(out, dict) else None
            if aid:
                started.setdefault(aid, []).append((who, cid, st))
                joined["call names an agent that has a file" if aid in files else "call names an agent with no file"] += 1
        if name == "SendMessage":
            sends[(side, ",".join(f"{k}:{type(v).__name__}" for k, v in sorted(inp.items())))] += 1
            out = r[2] if r else None
            sendres[(side, ",".join(sorted(out)) if isinstance(out, dict) else shape(out), "error" if r and r[3].get("is_error") else "")] += 1
        if name == "SubagentHandback":
            hb[(side, ",".join(sorted(inp)), ",".join(sorted(r[2])) if r and isinstance(r[2], dict) else shape(r[2]) if r else "no result", "error" if r and r[3].get("is_error") else "")] += 1
        if name == "TaskStop":
            stopin[(side, ",".join(sorted(inp)), "an agent's" if (inp.get("task_id") or inp.get("shell_id")) in files else "another's", ",".join(sorted(r[2])) if r and isinstance(r[2], dict) else shape(r[2]) if r else "no result")] += 1
    notes = collections.defaultdict(list)
    for who, L in texts.items():
        for i, d in enumerate(L):
            t = text((d.get("message") or {}).get("content")) if d.get("type") == "user" else text((d.get("attachment") or {}).get("prompt")) if (d.get("attachment") or {}).get("type") == "queued_command" else ""
            if "<task-notification>" in t[:400]:
                tid = re.search(r"<task-id>([^<]+)<", t)
                st = re.search(r"<status>([a-z-]+)<", t)
                if tid and tid.group(1) in files:
                    notes[tid.group(1)].append((who, st.group(1) if st else "none", t))
            o = (d.get("origin") or (d.get("attachment") or {}).get("origin") or {})
            if isinstance(o, dict) and o.get("kind") == "peer":
                back[("main" if who is None else "sub", d["type"], "sender has a file" if o.get("senderTaskId") in files else "sender has none" if o.get("senderTaskId") else "no senderTaskId", f"handback={o.get('handback')}", "from=" + ("name" if o.get("from") == o.get("name") else "id" if o.get("from") == o.get("senderTaskId") else "other"))] += 1
    for a, L in texts.items():
        if a is None:
            continue
        m = files[a][:-6] + ".meta.json"
        if os.path.exists(m):
            v = json.load(open(m))
            meta[",".join(sorted(v))] += 1
            types[str(v.get("agentType"))] += 1
            for k in v:
                if k not in ("description", "agentType", "toolUseId", "name", "worktreePath", "cwd"):
                    metavals[(k, str(v[k]) if isinstance(v[k], (bool, int)) or k in ("model", "status", "spawnDepth", "permissionMode", "stopReason") else type(v[k]).__name__)] += 1
            if v.get("toolUseId"):
                joined["its toolUseId is a call here" if v["toolUseId"] in calls else "its toolUseId is of no call"] += 1
                if v["toolUseId"] in calls:
                    parents["the main thread" if calls[v["toolUseId"]][0] is None else "an agent"] += 1
        else:
            meta["no meta.json"] += 1
        starts[len(started.get(a, []))] += 1
        origins = [d for d in L if d.get("type") == "user"]
        first[(shape((L[0].get("message") or {}).get("content")) if L else "empty", "promptId" if L and L[0].get("promptId") else "")] += 1
        models[len({d["message"].get("model") for d in L if d.get("type") == "assistant" and not str(d["message"].get("model")).startswith("<")})] += 1
        lastd = next((d for d in reversed(L) if d.get("type") in ("user", "assistant")), {})
        lm = lastd.get("message") or {}
        kind = lastd.get("type", "?")
        if lastd.get("isApiErrorMessage"):
            how = "an API error (" + str(lastd.get("error")) + ")"
        elif kind == "assistant":
            how = f"assistant {lm.get('stop_reason')} " + "+".join(b.get("type") for b in lm.get("content") or [])
        else:
            b = (lm.get("content") or [{}]) if isinstance(lm.get("content"), list) else [{}]
            how = "user " + ("marker" if "[Request interrupted" in text(lm.get("content")) or "[Request interrupted" in json.dumps(b)[:3000] else str(b[0].get("type")) if isinstance(b[0], dict) else "text")
            tid = b[0].get("tool_use_id") if isinstance(b[0], dict) else None
            how += f" of {calls[tid][2]}" if tid in calls else ""
        ns = [(w, s) for w, s, _ in notes.get(a, [])]
        st = "/".join(s for _, _, s in started.get(a, [])) or "no start"
        ends[(st, "+".join(sorted({s for _, s in ns})) or "no notification", how)] += 1
        reuse[(f"{len(ns)} notifications", f"{sum(1 for d in origins if isinstance(d.get('origin'), dict) and d['origin'].get('kind') == 'coordinator')} messages from its parent")] += 1
        if any(d.get("isApiErrorMessage") for d in L):
            limit[(",".join(sorted({str(d.get("error")) for d in L if d.get("isApiErrorMessage")})), "+".join(s for _, s in ns) or "no notification", "last line" if lastd.get("isApiErrorMessage") else "went on")] += 1

show("meta.json fields", meta); show("its values that are no text", metavals); show("types", types)
show("agents joined to calls", joined); show("starts of one agent, by calls that name it", starts); show("parent by its call", parents)
show("Agent calls: input", inputs); show("their results' fields", results); show("their results' status", status)
show("SendMessage", sends); show("its result", sendres); show("SubagentHandback: input, result", hb); show("TaskStop", stopin)
show("peer lines: where, line, sender", back)
show("how each agent's file ends: start's status, notification, last line", ends, 60)
show("notifications and messages an agent", reuse); show("API errors in agents' files", limit)
show("models in one agent's file", models); show("first line's content", first)
