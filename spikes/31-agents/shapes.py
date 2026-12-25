#!/usr/bin/env python3
"""EXP-20261225-8eskt4, run 1: what Claude Code's transcripts hold of agents and of who said a line. Counts, names of
fields, kinds and versions; never a text, an id or a path. PROJECTS=<config>/projects, ~/.claude's when unset."""
import collections, glob, json, os, re, sys

ROOT = os.environ.get("PROJECTS", os.path.expanduser("~/.claude/projects"))
C = collections.Counter


def show(title, counts, n=40):
    print(f"\n== {title}")
    for k, v in sorted(counts.items(), key=lambda x: (-x[1], str(x[0])))[:n]:
        print(f"{v:7} {k if isinstance(k, str) else ' | '.join(map(str, k))}")


def lines(path):
    for raw in open(path, errors="replace"):
        try:
            yield json.loads(raw)
        except ValueError:
            pass


def text(c):
    return c if isinstance(c, str) else "\n\n".join(b.get("text", "") for b in c if isinstance(b, dict)) if isinstance(c, list) else ""


def opening(t):
    """How a line that is not a person's begins, as one of a few known ways."""
    for name in ("Another Claude session sent a message", "<task-notification>", "<teammate-message", "<agent-message", "<command-", "<local-command", "<bash-",
                 "<system-reminder>", "[Request interrupted", "This session is being continued", "The coordinator sent a message"):
        if t.lstrip().startswith(name):
            return name
    m = re.match(r"\s*<([a-z-]+)[ >]", t)
    return f"<{m.group(1)}>" if m else "words"


version = lambda d: ".".join(str(d.get("version", "?")).split(".")[:3])
mains = glob.glob(f"{ROOT}/*/*.jsonl")
subs = glob.glob(f"{ROOT}/*/*/subagents/**/*.jsonl", recursive=True)
print(f"{len(mains)} sessions, {len(subs)} agents' files")

origins, unsaid, okeys, queued, qkeys, first, last, untold = C(), C(), C(), C(), C(), {}, {}, C()
twice, human, note_keys, note_status, note_both, hq = C(), C(), C(), C(), C(), C()
stops, api = C(), C()
for path in mains + subs:
    side = "sub" if path in set() or "/subagents/" in path else "main"
    L = list(lines(path))
    users = [(i, d) for i, d in enumerate(L) if d.get("type") == "user"]
    said = collections.defaultdict(list)
    for i, d in users:
        said[text((d.get("message") or {}).get("content")).strip()].append(i)
    qops = collections.defaultdict(list)
    for i, d in enumerate(L):
        if d.get("type") == "queue-operation":
            hq[(side, "queue-operation", d.get("operation"), "with content" if d.get("content") else "none")] += 1
            if isinstance(d.get("content"), str):
                qops[d["content"].strip()].append((i, d.get("operation")))
    for i, d in users:
        m = (d.get("message") or {}).get("content")
        blocks = {b.get("type") for b in m if isinstance(b, dict)} if isinstance(m, list) else {"string"}
        if "tool_result" in blocks:
            continue
        o = d.get("origin")
        k = o.get("kind") if isinstance(o, dict) else None
        flags = ",".join(f for f in ("isMeta", "isCompactSummary", "isSynthetic", "isVisibleInTranscriptOnly") if d.get(f))
        if k:
            origins[(side, k, opening(text(m)), flags)] += 1
            okeys[(k, ",".join(sorted(o)))] += 1
            first[k] = min(first.get(k, "9"), version(d), key=lambda v: [int(x) if x.isdigit() else 0 for x in v.split(".")])
        else:
            unsaid[(side, opening(text(m)), flags, "sidechain" if d.get("isSidechain") else "")] += 1
            last[opening(text(m))] = max(last.get(opening(text(m)), "0"), version(d), key=lambda v: [int(x) if x.isdigit() else 0 for x in v.split(".")])
    for i, d in enumerate(L):
        a = d.get("attachment") if d.get("type") == "attachment" else None
        if not a or a.get("type") != "queued_command":
            continue
        o = a.get("origin")
        k = o.get("kind") if isinstance(o, dict) else a.get("commandMode") or "none"
        p = text(a.get("prompt")).strip()
        qkeys[(k, ",".join(sorted(a)))] += 1
        queued[(side, k, a.get("commandMode"), opening(p))] += 1
        near = [j for j in said.get(p, []) if j > i]
        before = [j for j in said.get(p, []) if j < i]
        twice[(side, k, "a user line after says it" if near else "a user line before says it" if before else "no user line says it",
               "/".join(sorted({op for _, op in qops.get(p, [])})) or "no queue-operation")] += 1
    # notifications: their fields, and one event told twice
    ids = C()
    for i, d in enumerate(L):
        t = text((d.get("message") or {}).get("content")) if d.get("type") == "user" else text((d.get("attachment") or {}).get("prompt")) if (d.get("attachment") or {}).get("type") == "queued_command" else ""
        if "<task-notification>" not in t[:400]:
            continue
        inner = t.split("<task-notification>", 1)[1]
        tags = re.findall(r"<([a-z-]+)>", inner.split("<result>")[0])
        tail = re.findall(r"</result>\s*<([a-z-]+)>", inner)
        note_keys[(side, d["type"], ",".join(dict.fromkeys(tags + (["result"] if "<result>" in inner else []) + tail)))] += 1
        st = re.search(r"<status>([a-z-]+)</status>", inner)
        tt = re.search(r"<task-type>([a-z_-]+)</task-type>", inner)
        note_status[(side, st.group(1) if st else "no status", tt.group(1) if tt else "no type")] += 1
        tid = re.search(r"<task-id>([^<]+)</task-id>", inner)
        if tid:
            ids[(tid.group(1), st.group(1) if st else "", d["type"])] += 1
    for (tid, st, ty), n in ids.items():
        note_both[(side, "in both" if any(k[0] == tid and k[1] == st and k[2] != ty for k in ids) else "in one", f"{n} times" if n > 1 else "once")] += 1

show("user lines with an origin: where, kind, how it begins, flags", origins)
show("their origin's fields", okeys)
print("\nfirst version with each:", first)
show("user lines without: where, how it begins, flags", unsaid)
print("\nlast version of each:", last)
show("queued_command: where, kind, mode, how it begins", queued)
show("their fields", qkeys)
show("the same words in a user line of the file", twice)
show("queue-operation", hq)
show("notifications: where, line, fields", note_keys)
show("notifications: where, status, type", note_status)
show("one task and status, told in a user line and in an attachment", note_both)
