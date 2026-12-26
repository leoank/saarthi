#!/usr/bin/env python3
"""compare.py <old hub.db> <new hub.db> [processes]: what a hub of 0.29 had against what `migrate-v1` made of it.

It has none of the hub's code: the lines and hooks are read as Claude Code wrote them, the new record's facts by the few lines of
protobuf below. Both files are only read. It prints counts and sums, never a word, a name or a path; a session that differs is named by its
row in the old file. "as said" is a difference that the guide lists (docs/guide/src/setup/new-record.md), "NOT EXPLAINED" one that nothing does."""
import collections, hashlib, json, multiprocessing, sqlite3, sys, time

OLD, NEW = sys.argv[1:3]
WORKERS = int(sys.argv[3]) if len(sys.argv) > 3 else 3
Count = collections.Counter
KEPT = {"UserPromptSubmit", "Notification", "Stop", "SessionEnd"}  # hooks of which something is asked later


def ro(path):
    c = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    c.text_factory = lambda b: b.decode("utf-8", "surrogateescape")
    return c


def fields(b):
    """The fields of a message, each as its number and its bytes or whole number."""
    i, n = 0, len(b)
    while i < n:
        key = shift = 0
        while True:
            x = b[i]; i += 1; key |= (x & 127) << shift; shift += 7
            if x < 128: break
        if key & 7 in (0, 2):
            v = shift = 0
            while True:
                x = b[i]; i += 1; v |= (x & 127) << shift; shift += 7
                if x < 128: break
            if key & 7 == 2:
                v, i = b[i:i + v], i + v
        else:
            size = 8 if key & 7 == 1 else 4
            v, i = b[i:i + size], i + size
        yield key >> 3, v


def msg(b):
    out = {}
    for k, v in fields(b): out.setdefault(k, []).append(v)
    return out


def text(m, k):
    return m[k][-1].decode("utf-8", "surrogateescape") if k in m else ""


ITEM, TURN, USAGE, STATE, REQUEST, CLOSED, AGENT, AT_WORK = 1, 2, 3, 4, 5, 6, 8, 9
FACTS = {1: "items", 2: "turns", 3: "usage", 4: "states", 5: "requests", 6: "requests closed", 8: "agents", 9: "agents listed"}
REASONS = ["unspecified", "done", "interrupted", "error", "killed", "session ended"]


def sha(x):
    return hashlib.blake2b(x if isinstance(x, bytes) else x.encode("utf-8", "surrogateescape"), digest_size=12).digest()


def session(job):
    """One session, old against new, through whom it inherits."""
    row, node, own, n, chain = job
    old, new = ro(OLD), ro(NEW)
    c, bad = Count(), []
    lines, hooks, stops, broke = [], {}, [], Count()
    asked = {}   # by line: what a prompt or an answer in it has to be found as
    last_usage = None
    for seq, source, kind, payload, line in old.execute(
            "SELECT seq, source, kind, payload, line_id FROM events WHERE node_id = ? AND session_id = ? ORDER BY seq", (node, own)):
        source = source.removeprefix("EVENT_SOURCE_")
        c[f"old: {source.lower()} {kind if source != 'TRANSCRIPT' else 'lines'}"] += 1
        if source == "TRANSCRIPT":
            name = line or f"line-{seq}"
            lines.append((name, sha(payload)))
            if kind in ("user", "assistant"):
                try: v = json.loads(payload)
                except ValueError: c["old: lines that are no JSON"] += 1; continue
                want, content = [], (v.get("message") or {}).get("content")
                if isinstance(content, list):
                    for b in content:
                        if not isinstance(b, dict): continue
                        if b.get("type") == "text" and kind == "assistant" and b.get("text", "").strip():
                            by = "an API error's words" if v.get("isApiErrorMessage") else "Claude Code's own words" if v["message"].get("model") == "<synthetic>" else "says"
                            want.append((by, sha(b["text"].strip())))
                        if b.get("type") == "tool_use": want.append(("calls", sha(b.get("id", ""))))
                        if b.get("type") == "tool_result": want.append(("result", sha(b.get("tool_use_id", ""))))
                if want: asked[name] = want
        elif source == "HOOK" and kind in KEPT:
            hooks[f"hook-{seq}"] = sha(payload)
            if kind == "Stop":
                stops.append((json.loads(payload).get("last_assistant_message") or "").strip())
        elif kind in ("interrupted", "killed"): broke[kind] += 1
        elif kind == "usage": last_usage = payload
    # What the session reads now: its own, and each ancestor's up to the least point on the way.
    have, bodies, ends, begun, over, errors, own_lines = [], {}, [], set(), set(), set(), set()
    for depth, (m, upto) in enumerate(chain):
        lo, hi = m << 32, m << 32 | min(upto, 0xffffffff)
        for id, kind, name, body in new.execute("SELECT id, kind, name, body FROM records WHERE id > ? AND id <= ? ORDER BY id", (lo, hi)):
            if kind == 1:
                have.append((id & 0xffffffff, name, sha(body)))
                if depth == 0: own_lines.add(name)
            elif depth == 0:
                c[f"new: records of kind {['', 'line', 'hook', 'before', 'agent'][kind]}"] += 1
                if kind == 2:
                    was = hooks.pop(name, None)
                    if was != sha(body): c["NOT EXPLAINED: a hook's body is another, or of none"] += 1; bad.append("hook")
        for id, body in new.execute("SELECT id, body FROM events WHERE id > ? AND id <= ? ORDER BY id", (lo, hi)):
            e = msg(body)
            found = bodies.setdefault(text(e, 4), []) if text(e, 4) in asked else None
            if depth == 0: c["new: events"] += 1
            for f in e.get(5, []):
                for k, v in fields(f):
                    if depth == 0: c[f"new: facts, {FACTS.get(k, k)}"] += 1
                    if k == ITEM and found is not None: found.append(msg(v))
                    if k == AGENT: errors.add(sha(text(msg(v), 8).strip()))
                    if k == TURN:
                        t = msg(v)
                        if 2 in t: errors |= {sha(text(msg(t[2][-1]), i).strip()) for i in (2, 3)}
                    if k == TURN and depth == 0:
                        t = msg(v)
                        if 2 in t:
                            end = msg(t[2][-1]); reason = end.get(1, [0])[-1]
                            if text(t, 1) not in over: ends.append((reason, text(end, 2).strip()))
                            over.add(text(t, 1)); c[f"new: turns, {REASONS[reason]}"] += 1
                        else: begun.add(text(t, 1))
    have.sort()
    have = [(name, h) for _, name, h in have]
    c["new: lines its sessions read"] += len(have)
    if have != lines:
        a, b = dict(lines), dict(have)
        for what, k in [("lines missing", len(a.keys() - b.keys())), ("lines from nowhere", len(b.keys() - a.keys())),
                        ("lines with other bytes", sum(a[x] != b[x] for x in a.keys() & b.keys() & own_lines)), ("lines there twice", len(have) - len(b))]:
            if k: c[f"NOT EXPLAINED: {what}"] += k
        # A fork wrote its parent's lines down again, under its own id: they are read from the parent now.
        for x in a.keys() & b.keys() - own_lines:
            if a[x] == b[x]: continue
            mine, theirs = [json.loads(db.execute(q, args).fetchone()[0]) for db, q, args in [
                (old, "SELECT payload FROM events WHERE node_id = ? AND session_id = ? AND line_id = ?", (node, own, x)),
                (new, "SELECT body FROM records WHERE kind = 1 AND name = ? AND id >> 32 IN (%s)" % ",".join(str(m) for m, _ in chain), (x,))]]
            apart = {k for k in mine.keys() | theirs.keys() if mine.get(k) != theirs.get(k)}
            if apart <= {"sessionId", "forkedFrom", "session_id"}: c["a fork's copies that differ from the parent's line in the session's id alone"] += 1
            elif apart <= {"sessionId", "cwd", "attachment", "rendered"}: c["a fork's copies that differ from it in the session's id and the directory it was forked into"] += 1
            else: c[f"NOT EXPLAINED: a fork's copies that differ from the parent's line in {len(apart)} fields, {sorted(apart)[:6]}"] += 1
        if [x for x, _ in lines if x in b] != [x for x, _ in have if x in a]: c["NOT EXPLAINED: sessions whose lines have another order"] += 1
        bad.append("lines")
    if hooks: c["NOT EXPLAINED: hooks missing"] += len(hooks); bad.append("hooks")
    # What was said, called and answered stands as an item of the very line.
    for name, want in asked.items():
        items = bodies.get(name, [])
        says = Count(sha(text(i, 3).strip()) for i in items); ids = {sha(text(i, 1)) for i in items}
        for what, h in want:
            c[f"looked for: {what}"] += 1
            if (h in ids if what in ("calls", "result") else says[h]): continue
            # An error's words are its turn's, and an agent's.
            if what == "an API error's words" and any(e == h for e in errors): c["an API error's words, which its turn or its agent has"] += 1; continue
            if what == "an API error's words": c["an API error's words that its line alone has: it was tried again, or its turn began before the hub knew of the session"] += 1; continue
            c[f"NOT EXPLAINED: no item: {what}"] += 1; bad.append(f"no item: {what}")
    # Each reply that a Stop hook told of ends a turn, in the same order.
    c["Stop hooks"] += len(stops)
    replies = iter([r for why, r in ends if why in (1, 0)])
    lost = sum(all(r != s for r in replies) for s in stops if s) if stops else 0
    if lost:
        there = Count(r for _, r in ends)
        gone = sum((Count(s for s in stops if s) - there).values())
        c["replies of Stop hooks out of order among the ends"] += lost - gone
        if gone: c["replies of Stop hooks that end no turn"] += gone; bad.append("stops")
    c["old: turns broken off that the node told of"] += sum(broke.values())
    open_turns = begun - over
    c["turns without an end"] += len(open_turns)
    usage = {}
    if last_usage:
        usage = {m: (x.get("messages", 0), x.get("input_tokens", 0), x.get("output_tokens", 0), x.get("cache_read_input_tokens", 0), x.get("cache_creation_input_tokens", 0))
                 for m, x in json.loads(last_usage).items() if not m.startswith("<")}
    return row, c, sorted(set(bad)), usage, len(open_turns)


def show(title, c, only=""):
    print(f"\n== {title}")
    for k, v in sorted(c.items()):
        if v and k.startswith(only): print(f"{v:>12,}  {k}")


def main():
    began = time.time()
    old, new = ro(OLD), ro(NEW)
    all = lambda c, q, *a: c.execute(q, a).fetchall()
    N = {(node, own): (n, id, parent, inherits, upto) for n, id, node, own, parent, inherits, upto in
         all(new, "SELECT n, id, node_id, harness_session, parent_id, inherits, upto FROM sessions")}
    O = all(old, "SELECT rowid, node_id, id, parent_id, ended_ms FROM sessions ORDER BY rowid")
    t = Count({"sessions, old": len(O), "sessions, new": len(N)})
    missing = [r for r, node, own, *_ in O if (node, own) not in N]
    if missing or len(N) != len(O): t["NOT EXPLAINED: sessions that are not in both"] = max(len(missing), abs(len(N) - len(O)))
    if len({v[1] for v in N.values()}) != len(N) or any(not (v[1].startswith("s_") and len(v[1]) == 26) for v in N.values()): t["NOT EXPLAINED: ids that are not new and one each"] = 1
    of = {v[0]: (v[3], v[4]) for v in N.values()}

    def chain(n):
        out, upto = [(n, 0xffffffff)], 0xffffffff
        while of[out[-1][0]][0] is not None:
            m, point = of[out[-1][0]]; upto = min(upto, point); out.append((m, upto))
        return out
    t["forks that read their first lines from another"] = sum(v[3] is not None for v in N.values())
    # The columns of a session's row, each as it was.
    ids = {(node, own): v[1] for (node, own), v in N.items()}
    same = ("harness cwd transcript_path launch pid account_label status started_ms ended_ms profile title title_source git_branch launched_by labels "
            "permission_mode prompt_suggestion background_tasks").split()
    cols = lambda more: ", ".join(["node_id", *more, *same])
    was = {r[:2]: r[2:] for r in all(old, f"SELECT {cols(['id', 'claude_token', 'parent_id'])} FROM sessions")}
    now = {r[:2]: r[2:] for r in all(new, f"SELECT {cols(['harness_session', 'account', 'parent_id'])} FROM sessions")}
    for k in was.keys() & now.keys():
        for name, a, b in zip(["account", "parent", *same], was[k], now[k]):
            if name == "parent" and a:
                a = {ids.get((k[0], a))} | {i for (_, own), i in ids.items() if own == a} | {a}
                if b in a: continue
            if a != b: t[f"NOT EXPLAINED: sessions whose {name} is another"] += 1
    show("sessions", t)

    # The conversations.
    jobs = [(r, node, own, N[node, own][0], chain(N[node, own][0])) for r, node, own, *_ in O if (node, own) in N]
    size = dict(all(old, "SELECT session_id, count(*) FROM events GROUP BY session_id"))
    jobs.sort(key=lambda j: -size.get(j[2], 0))
    ended = {r for r, _, _, _, at in O if at is not None}
    c, differs, told, still = Count(), {}, {}, 0
    with multiprocessing.Pool(WORKERS) as pool:
        for row, k, bad, usage, open_turns in pool.imap_unordered(session, jobs):
            c += k; told[row] = usage
            if row in ended and open_turns: still += open_turns
            if bad: differs[row] = bad
    c["NOT EXPLAINED: turns without an end in sessions that ended"] = still
    show("the old record", c, "old:"); show("the new one", c, "new:")
    show("said, called and answered, each looked for as an item of its line", Count({k: v for k, v in c.items() if k.startswith(("looked", "no item"))}))
    show("turns", Count({k: v for k, v in c.items() if "Stop" in k or "without an end" in k and "NOT" not in k}))
    show("differences of the conversations", Count({k: v for k, v in c.items() if "NOT" in k or k.startswith(("a fork", "an API"))}))
    print("   sessions with any:", {k: v for k, v in list(differs.items())[:12]} or "none")

    # Prompts, each that is counted in one alone by what its line is.
    P = {(node, own, line): at for node, own, line, at in all(old, "SELECT node_id, session_id, line_id, time_ms FROM session_prompts")}
    back = {v[1]: k for k, v in N.items()}
    Q = {(*back[id], line): (at, peer) for id, line, at, peer in all(new, "SELECT session_id, line_id, time_ms, peer FROM session_prompts")}
    p = Count({"old": len(P), "new, asked by a person": sum(x[1] == 0 for x in Q.values()), "new, another session's": sum(x[1] == 1 for x in Q.values()),
               "new, an agent's": sum(x[1] == 2 for x in Q.values()), "in both, at another time": sum(P[k] != Q[k][0] for k in P.keys() & Q.keys())})
    def of_line(k):
        r = old.execute("SELECT payload FROM events WHERE node_id = ? AND session_id = ? AND line_id = ?", k).fetchone()
        return json.loads(r[0]) if r else {}
    def begins(v):
        x = (v.get("message") or {}).get("content", (v.get("attachment") or {}).get("prompt", ""))
        if isinstance(x, list): x = next((b.get("text", "") for b in x if isinstance(b, dict) and b.get("type") == "text"), "")
        return x.lstrip()
    for k in P.keys() - Q.keys():
        v = of_line(k); n = N[k[:2]]
        if v.get("isCompactSummary"): why = "a compaction's summary, as said"
        elif n[3] is not None and any(m != n[0] and new.execute("SELECT 1 FROM records WHERE id >> 32 = ? AND kind = 1 AND name = ? AND (id & 4294967295) <= ?", (m, k[2], u)).fetchone() for m, u in chain(n[0])):
            why = "a copy in a fork, which reads its parent's now"
        elif begins(v).startswith("Caveat:") or v.get("isVisibleInTranscriptOnly"): why = "Claude Code's own"
        else: why = "NOT EXPLAINED: another"
        p[f"in the old alone: {why}"] += 1
    for k in Q.keys() - P.keys():
        v, peer = of_line(k), Q[k][1]
        if peer: why = "another session's or an agent's, counted apart, as said"
        elif v.get("type") == "attachment": why = "typed while Claude worked, and in no line of its own"
        elif begins(v).startswith(("<command-", "<bash-input")): why = "a command that prompts, or typed with !"
        elif isinstance((v.get("message") or {}).get("content"), list): why = "one with a picture or in parts, which the old hub did not count"
        else: why = "NOT EXPLAINED: another"
        p[f"in the new alone: {why}"] += 1
    p["in both, now another session's or an agent's, as said"] = sum(Q[k][1] > 0 for k in P.keys() & Q.keys())
    show("prompts", p)

    # Tokens: every message, and their sums by account, day and model.
    q = "SELECT node_id, {s}, message_id, time_ms, model, effort, {a}, input, output, cache_read, cache_write, tool_uses, request_id {h} FROM usage_messages {w}"
    U = {r[2]: r for r in all(old, q.format(s="session_id", a="sidechain", h="", w=""))}
    many = len(all(old, "SELECT 1 FROM usage_messages")) - len(U)
    V = {r[2]: (r[0], back[r[1]][1], *r[2:]) for r in all(new, q.format(s="session_id", a="agent <> ''", h=", cache_write_1h", w="WHERE copy = 0"))}
    u = Count({"messages, old": len(U), "messages, new": len(V), "copies marked in the new": all(new, "SELECT count(*) FROM usage_messages WHERE copy")[0][0],
               "messages the old counted twice": many,
               "NOT EXPLAINED: messages missing": len(U.keys() - V.keys()), "NOT EXPLAINED: messages from nowhere": len(V.keys() - U.keys())})
    names = "node session message time model effort agent input output cache_read cache_write tool_uses request".split()
    for k in U.keys() & V.keys():
        for name, a, b in zip(names, U[k], V[k]):
            if a == b: continue
            if name == "request" and not a: u["messages of before the old hub kept the request's id, which their lines have"] += 1
            else: u[f"NOT EXPLAINED: messages whose {name} is another"] += 1
    def sums(rows, answers, spans):
        served, on, out = dict(answers), collections.defaultdict(list), collections.defaultdict(lambda: [0] * 5)
        for own, account, at in spans: on[own].append((at, account))
        for x in on.values(): x.sort(key=lambda s: s[0])
        for r in rows:
            spans = on.get(r[1], [])
            account = served.get(r[12]) or next((a for at, a in reversed(spans) if at <= r[3]), spans[0][1] if spans else "")
            s = out[account, r[3] // 86_400_000, r[4]]
            for i, x in enumerate((1, *r[7:11])): s[i] += x
        return out
    A = sums(U.values(), all(old, "SELECT request_id, claude_token FROM answer_accounts"), all(old, "SELECT session_id, claude_token, from_ms FROM session_accounts ORDER BY rowid"))
    B = sums(V.values(), all(new, "SELECT request_id, account FROM answer_accounts"), [(back[s][1], a, at) for s, a, at in all(new, "SELECT session_id, account, from_ms FROM session_accounts ORDER BY rowid")])
    u["sums by account, day and model"] = len(A)
    u["NOT EXPLAINED: sums that differ"] = sum(A.get(k) != B.get(k) for k in A.keys() | B.keys())
    u["tokens written to the cache"] = sum(x[4] for x in B.values()); u["of those, for an hour, which the old did not tell apart and which cost more, "] = sum(r[13] for r in V.values())
    # The totals on a session's row against the last the node said.
    totals = {}
    for node, own, usage in all(new, "SELECT node_id, harness_session, usage FROM sessions"):
        m = collections.defaultdict(lambda: [0] * 5)
        for x in json.loads(usage or "[]"):
            for i, k in enumerate(("messages", "input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")): m[x["model"]][i] += x.get(k, 0)
        totals[node, own] = {k: tuple(v) for k, v in m.items()}
    for r, node, own, *_ in O:
        if (node, own) not in totals: continue
        a, b = told.get(r) or {}, totals[node, own]
        if a == b: u["sessions whose totals are the node's last word"] += 1; continue
        gap = lambda i: sum(x[i] for x in b.values()) - sum(x[i] for x in a.values())
        if not a: u["sessions whose node never said totals"] += 1
        elif gap(0) < 0 or gap(4) < 0: u["NOT EXPLAINED: sessions with fewer tokens than their node said"] += 1
        elif gap(0) == 0 and gap(1) == gap(3) == gap(4) == 0: u["sessions whose output alone is another, by its last count"] += 1
        else: u["sessions with more than their node had counted"] += 1
    show("tokens", u)

    # What is no conversation: every row, by every column both have.
    r = Count()
    rename = {"account": "claude_token", "default_account": "default_claude_token"}
    maps = {"answer_accounts": (), "label_rules": (), "usage_alerts": (), "people": (), "refusals": (), "activity": (), "calls": (), "tokens": (), "passkeys": (), "enrolments": (),
            "admin_sessions": (), "push_endpoints": (), "policies": ("text",), "nodes": ("last_seq",), "drafts": ("session_id",), "session_accounts": ("session_id",), "deleted_sessions": ("session_id", "harness_session")}
    for table, apart in maps.items():
        there = {x[1] for x in all(old, f"PRAGMA table_info({table})")}
        cols = [x[1] for x in all(new, f"PRAGMA table_info({table})") if rename.get(x[1], x[1]) in there and x[1] not in apart]
        a = Count(all(old, f"SELECT {', '.join(rename.get(x, x) if rename.get(x) in there else x for x in cols)} FROM {table}"))
        b = Count(all(new, f"SELECT {', '.join(cols)} FROM {table}"))
        r[f"{table}"] = sum(a.values())
        if a != b: r[f"NOT EXPLAINED: rows of {table} that are not in both"] = sum((a - b).values()) + sum((b - a).values())
    D = lambda c, k, own: Count((n, (own((n, s)) if own else s), x) for n, s, x in all(c, k))
    if D(old, "SELECT node_id, session_id, text FROM drafts", None) != D(new, "SELECT node_id, session_id, text FROM drafts", lambda k: back[k[1]][1] if k[1] in back else k[1]): r["NOT EXPLAINED: drafts of other sessions"] = 1
    if Count(all(old, "SELECT node_id, session_id FROM deleted_sessions")) != Count(all(new, "SELECT node_id, harness_session FROM deleted_sessions")): r["NOT EXPLAINED: deleted sessions' names"] = 1
    r["policies written by today's names"] = len(Count(all(old, "SELECT id, text FROM policies")) - Count(all(new, "SELECT id, text FROM policies")))
    a = {x[0]: x[1:] for x in all(old, "SELECT name, fingerprint, first_seen_ms, expires_ms, reminded_ms, default_model, usage_ms, five_hour_pct, five_hour_resets_s, seven_day_pct, seven_day_resets_s FROM claude_tokens")}
    b = {x[0]: x[1:] for x in all(new, "SELECT name, fingerprint, first_seen_ms, expires_ms, reminded_ms, default_model, windows_ms, five_hour_pct, five_hour_resets_s, seven_day_pct, seven_day_resets_s FROM accounts")}
    r["accounts"] = len(a); r["NOT EXPLAINED: accounts that differ"] = sum(a.get(k) != b.get(k) for k in a.keys() | b.keys())
    pend = "SELECT node_id, id, {s}, substr(kind, instr(kind, 'KIND')), {t}, created_ms, closed_ms{x} FROM {f}"
    a = {x[1]: x for x in all(old, pend.format(s="session_id", t="tool_name, tool_input", x=", resolution", f="pending"))}
    b = {x[1]: x for x in all(new, pend.format(s="session_id", t="tool, input", x=", by, decision", f="requests"))}
    r["requests"] = len(all(old, "SELECT 1 FROM pending"))
    for k in a.keys() | b.keys():
        x, y = a.get(k), b.get(k)
        how = json.loads(x[8] or "{}") if x else {}
        if not x or not y or x[:2] + x[3:8] != y[:2] + y[3:8] or x[2] != back.get(y[2], ("", ""))[1] or (how.get("by", ""), how.get("decision", "")) != y[8:]: r["NOT EXPLAINED: requests that differ"] += 1
    last = all(old, "SELECT max(last_seen_ms) FROM nodes")[0][0] - 7 * 86_400_000
    r["health"] = all(old, "SELECT count(*) FROM health")[0][0]; r["health of the last seven days"] = all(old, "SELECT count(*) FROM health WHERE time_ms >= ?", last)[0][0]
    r["NOT EXPLAINED: health of those days missing"] = r["health of the last seven days"] - all(new, "SELECT count(*) FROM health")[0][0]
    waits = all(old, "SELECT l.launched_by, l.labels, s.launched_by, s.labels FROM launches l LEFT JOIN sessions s ON s.node_id = l.node_id AND s.id = l.session_id")
    r["launches whose session came, which the new hub forgets then"] = sum(x[2] is not None for x in waits)
    r["launches whose session never came, left behind"] = sum(x[2] is None for x in waits)
    r["NOT EXPLAINED: launches that say more than their session's row"] = sum(x[2] is not None and x[0] != x[2] for x in waits)
    r["events set aside"] = all(new, "SELECT count(*) FROM set_aside")[0][0]
    r["to search: events"] = all(new, "SELECT count(*) FROM search_text")[0][0]
    show("all else, by rows", r)
    whole = c + t + p + u + r
    print("\nnot explained:", sum(v for k, v in whole.items() if "NOT" in k), f"  ({time.time() - began:.0f} s)")


if __name__ == "__main__":
    main()
