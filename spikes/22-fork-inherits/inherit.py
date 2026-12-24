#!/usr/bin/env python3
"""EXP-20261224-j0eeyq: what forks repeat in a v1 hub database, and whether a fork that inherits stays whole.
inherit.py sizes|forks|differ|cases <db> [<work db>]. The database is only read; counts and sizes are all it prints."""
import collections, hashlib, json, os, sqlite3, sys, time

what, src = sys.argv[1], sys.argv[2]
v1 = sqlite3.connect(f"file:{src}?mode=ro", uri=True)
T = "EVENT_SOURCE_TRANSCRIPT"
q = lambda sql, *a: v1.execute(sql, a).fetchall()
one = lambda sql, *a: q(sql, *a)[0][0]
mb = lambda n: f"{(n or 0) / 1e6:.1f} MB"


def sizes():
    page, pages, free = (one(f"PRAGMA {p}") for p in ("page_size", "page_count", "freelist_count"))
    print(f"file {mb(page * pages)}, free pages {mb(page * free)}")
    for (t,) in q("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'search_t%_%' ORDER BY name"):
        print(f"  {t}: {one(f'SELECT count(*) FROM {t}')}")
    try:
        for n, b in q("SELECT name, sum(pgsize) FROM dbstat GROUP BY name ORDER BY 2 DESC LIMIT 12"):
            print(f"  pages of {n}: {mb(b)}")
    except sqlite3.OperationalError as e:
        print("  no dbstat:", e)
    print("events by source and kind, the largest:")
    for s, k, n, b in q("SELECT source, kind, count(*), sum(length(CAST(payload AS BLOB))) FROM events GROUP BY 1,2 ORDER BY 4 DESC LIMIT 16"):
        print(f"  {s} {k}: {n}, {mb(b)}")
    print("sessions live", one("SELECT count(*) FROM sessions WHERE ended_ms IS NULL"), "ended", one("SELECT count(*) FROM sessions WHERE ended_ms IS NOT NULL"))
    # retention leaves at most 20 `user` lines and no `assistant` line; a session that answered has usage rows
    print("sessions with answers counted and no assistant line held (thinned):",
          one("SELECT count(*) FROM sessions s WHERE EXISTS (SELECT 1 FROM usage_messages u WHERE u.node_id=s.node_id AND u.session_id=s.id)"
              " AND NOT EXISTS (SELECT 1 FROM events e WHERE e.node_id=s.node_id AND e.session_id=s.id AND e.source=? AND e.kind='assistant')", T))
    print("sessions with no transcript line at all:",
          one("SELECT count(*) FROM sessions s WHERE NOT EXISTS (SELECT 1 FROM events e WHERE e.node_id=s.node_id AND e.session_id=s.id AND e.source=?)", T))
    print("sessions with events and no row:", one("SELECT count(*) FROM (SELECT DISTINCT node_id, session_id FROM events) e WHERE NOT EXISTS (SELECT 1 FROM sessions s WHERE s.node_id=e.node_id AND s.id=e.session_id)"))
    print("session ids on two nodes:", one("SELECT count(*) FROM (SELECT id FROM sessions GROUP BY id HAVING count(*) > 1)"))
    print("lines of the five longest:", [n for (n,) in q("SELECT count(*) FROM events WHERE source=? GROUP BY node_id, session_id ORDER BY 1 DESC LIMIT 5", T)])


def norm(p):
    """A payload's hash, but for what a fork rewrites by rule: its session's id."""
    d = json.loads(p)
    d.pop("sessionId", None)
    return hashlib.sha256(json.dumps(d, sort_keys=True).encode()).digest()[:8]


def lines(s):
    """(id, side, parent uuid, hash, kind, payload) of a session's transcript lines, in the order `rebuild` reads them."""
    for i, kind, p in q("SELECT line_id, kind, payload FROM events WHERE node_id=? AND session_id=? AND source=? AND line_id IS NOT NULL ORDER BY seq", *s, T):
        d = json.loads(p)
        yield i, d.get("isSidechain") is True, d.get("parentUuid"), norm(p), kind, p


SESSIONS = {(n, i): (p, c) for n, i, p, c in q("SELECT node_id, id, parent_id, cwd FROM sessions")}
BY_ID = collections.defaultdict(list)
for k in SESSIONS:
    BY_ID[k[1]].append(k)


def parent(k):
    """The parent the hub names, on the same node first; None when it does not hold it."""
    p = SESSIONS[k][0]
    same = [x for x in BY_ID.get(p, []) if x != k]
    return next((x for x in same if x[0] == k[0]), same[0] if same else None) if p else None


def descent(k):
    out = []
    while k and k not in out:
        out.append(k)
        k = parent(k)
    return out


def forks():
    named = [k for k in SESSIONS if SESSIONS[k][0]]
    count, total = q("SELECT count(*), sum(length(CAST(payload AS BLOB))) FROM events WHERE source=?", T)[0]
    print(f"sessions {len(SESSIONS)}, with a parent named {len(named)}, the parent held for {sum(parent(k) is not None for k in named)}, on the same node for {sum(parent(k) is not None and parent(k)[0] == k[0] for k in named)}")
    held = collections.defaultdict(list)  # every line id, and who holds it
    for n, sid, i, b in v1.execute("SELECT node_id, session_id, line_id, length(CAST(payload AS BLOB)) FROM events WHERE source=? AND line_id IS NOT NULL", (T,)):
        held[i].append(((n, sid), b))
    twice = [v for v in held.values() if len(v) > 1]
    extra = sum(sum(b for _, b in v[1:]) for v in twice)
    print(f"transcript lines {count}, {mb(total)}; ids in more than one session {len(twice)}, copies past the first {sum(len(v) - 1 for v in twice)} lines, {mb(extra)}, {100 * extra / (total or 1):.2f}% of the lines' bytes")
    pairs = collections.Counter((v[a][0], v[b][0]) for v in twice for a in range(len(v)) for b in range(a + 1, len(v)))
    line = {k: set(descent(k)) for k in SESSIONS}
    direct = sum(b in line.get(a, ()) or a in line.get(b, ()) for a, b in pairs)
    cousins = sum(not (b in line.get(a, ()) or a in line.get(b, ())) and bool(line.get(a, set()) & line.get(b, set())) for a, b in pairs)
    unlinked = sorted((n for (a, b), n in pairs.items() if not line.get(a, set()) & line.get(b, set())), reverse=True)
    print(f"pairs of sessions sharing lines {len(pairs)}: {direct} in one line of descent, {cousins} with an ancestor in common only, {len(unlinked)} with no link the hub knows (lines shared: {unlinked[:8]})")
    print("each fork whose parent is held: its lines and bytes; those the parent holds; of the parent's main lines; with the same bytes but for the session id; another directory; another node")
    for k in sorted(named, key=str):
        p = parent(k)
        if p:
            c, ph = list(lines(k)), {x[0]: x for x in lines(p)}
            both = [x for x in c if x[0] in ph]
            print(f"  {len(c)}, {mb(sum(len(x[5].encode()) for x in c))}; {len(both)}, {mb(sum(len(x[5].encode()) for x in both))}; of {sum(not x[1] for x in ph.values())}; "
                  f"same {sum(x[3] == ph[x[0]][3] for x in both)}; {SESSIONS[k][1] != SESSIONS[p][1]}; {k[0] != p[0]}")


def differ():
    """The paths of the keys in which a fork's copy of a line differs from its parent's: names, no values."""
    def paths(a, b, at=""):
        if isinstance(a, dict) and isinstance(b, dict):
            return [x for k in {*a, *b} for x in (paths(a[k], b[k], f"{at}.{k}") if k in a and k in b else [f"{at}.{k} on one side"])]
        if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
            return [x for i, j in zip(a, b) for x in paths(i, j, at + "[]")]
        return [] if a == b else [at]
    seen, n = collections.Counter(), 0
    for k in SESSIONS:
        if parent(k):
            ph = {x[0]: x[5] for x in lines(parent(k))}
            for x in lines(k):
                if x[0] in ph and x[5] != ph[x[0]]:
                    n += 1
                    for p in set(paths(json.loads(x[5]), json.loads(ph[x[0]]))) or {"only the text, not the JSON"}:
                        seen[x[4] + p] += 1
    print(n, "copied lines are not the parent's bytes; the keys that differ:", *seen.most_common(30), sep="\n  ")


class V2:
    """The least that inherits. A session's own records are at (session, seq); `lineage` says whose records it
    reads before its own (`inherits`) and up to which seq; `parent` is what History shows and outlives that."""

    # Who a session reads from: itself, then each ancestor up to the least point on the way.
    CHAIN = """WITH RECURSIVE chain(s, upto) AS (SELECT ?1, 9223372036854775807 UNION ALL
                 SELECT l.inherits, min(l.upto, chain.upto) FROM chain JOIN lineage l ON l.session = chain.s WHERE l.inherits IS NOT NULL)"""

    def __init__(self, path):
        if os.path.exists(path):
            os.unlink(path)
        self.db = sqlite3.connect(path, isolation_level=None)
        self.db.executescript("""
          CREATE TABLE records (session TEXT NOT NULL, seq INTEGER NOT NULL, id TEXT NOT NULL, side INTEGER NOT NULL, up TEXT, hash BLOB,
                                kind TEXT NOT NULL, bytes TEXT NOT NULL, PRIMARY KEY (session, seq));
          CREATE UNIQUE INDEX records_by_id ON records (session, id);
          CREATE TABLE lineage (session TEXT PRIMARY KEY, parent TEXT NOT NULL, inherits TEXT, upto INTEGER NOT NULL);
          CREATE INDEX lineage_by_parent ON lineage (inherits);
          CREATE TABLE deleted (session TEXT PRIMARY KEY);""")

    def read(self, s, after=0, limit=-1):
        """(seq, id, side, parent uuid, hash), as a client or a restore reads the session."""
        return self.db.execute(f"{self.CHAIN} SELECT r.seq, r.id, r.side, r.up, r.hash FROM chain CROSS JOIN records r ON r.session = chain.s AND r.seq <= chain.upto AND r.seq > ?2 ORDER BY r.seq LIMIT ?3", (s, after, limit)).fetchall()

    def ingest(self, s, i, *rest):
        """A line a node sends: dropped for a deleted session, or when the session has it along its line of descent.
        `CROSS JOIN` and `+` keep SQLite on the index by id: left to choose, it walks every record for each line."""
        if self.db.execute("SELECT 1 FROM deleted WHERE session = ?", (s,)).fetchone():
            return False
        if self.db.execute(f"{self.CHAIN} SELECT 1 FROM chain CROSS JOIN records r ON r.session = chain.s AND r.id = ?2 AND +r.seq <= chain.upto LIMIT 1", (s, i)).fetchone():
            return False
        at = self.db.execute("SELECT 1 + max(coalesce((SELECT max(seq) FROM records WHERE session = ?1), 0), coalesce((SELECT upto FROM lineage WHERE session = ?1), 0))", (s,)).fetchone()[0]
        self.db.execute("INSERT INTO records VALUES (?,?,?,?,?,?,?,?)", (s, at, i, *rest))
        return True

    def give(self, s):
        """Each session that inherits from s gets a copy of its own, at the seqs it already shows: no cursor
        moves, nor the point of a session that inherits from it in turn."""
        n = 0
        for c, upto in self.db.execute("SELECT session, upto FROM lineage WHERE inherits = ?", (s,)).fetchall():
            n += self.db.execute(f"INSERT INTO records {self.CHAIN} SELECT ?2, r.seq, r.id, r.side, r.up, r.hash, r.kind, r.bytes FROM chain CROSS JOIN records r ON r.session = chain.s AND r.seq <= min(chain.upto, ?3)", (s, c, upto)).rowcount
            self.db.execute("UPDATE lineage SET inherits = NULL WHERE session = ?", (c,))
        return n

    def delete(self, s, give=True):
        n = self.give(s) if give else 0
        for sql in ("DELETE FROM records WHERE session = ?", "DELETE FROM lineage WHERE session = ?", "INSERT INTO deleted VALUES (?)"):
            self.db.execute(sql, (s,))
        return n

    def thin(self, s):
        n = self.give(s)
        self.db.execute("DELETE FROM records WHERE session = ?1 AND seq NOT IN (SELECT seq FROM records WHERE session = ?1 AND kind = 'user' ORDER BY seq LIMIT 20)", (s,))
        return n


def conversation(view):
    """The ids of what claude continues: from the last main line back through the parents, for a missing one the line before (`rebuild`)."""
    main = [(i, up) for i, side, up in view if not side]
    at, out, n = {i: n for n, (i, _) in enumerate(main)}, [], len(main) - 1
    while n >= 0:
        i, up = main[n]
        out.append(i)
        n = at[up] if up in at and at[up] < n else (n - 1 if up else -1)
    return out


def cases():
    name = "/".join
    kids = [k for k in SESSIONS if parent(k)]
    order = sorted(set(kids) | {p for k in kids for p in descent(k)}, key=lambda k: (len(descent(k)), str(k)))
    kids = [k for k in order if parent(k)]
    parents = [k for k in order if k in {parent(x) for x in kids}]
    keep = [k for k in kids if k not in parents]
    # sessions of no family, across the range of sizes: nothing of theirs may change
    others = sorted((n, node, i) for node, i, n in q("SELECT node_id, session_id, count(*) FROM events WHERE source=? AND line_id IS NOT NULL GROUP BY 1,2", T) if (node, i) not in order and (node, i) in SESSIONS)
    others = [x[1:] for x in others[:: max(1, len(others) // 8)]]
    order += others
    v2, before, n_of, stats, t = V2(sys.argv[3]), {}, {}, collections.Counter(), time.time()
    v2.db.execute("BEGIN")
    for k in order:
        before[k] = mine = list(lines(k))
        n, upto = 0, 0
        if k in kids:
            # inherits its first lines as far as the parent holds them, in the parent's order
            there = {r[1]: r for r in v2.read(name(parent(k)))}
            for i, _, _, h, _, _ in mine:
                if i not in there or there[i][0] <= upto:
                    break
                stats["inherited lines whose bytes are not the parent's"] += there[i][4] != h
                n, upto = n + 1, there[i][0]
            stats["forks that inherit"] += n > 0
            stats["forks' lines"] += len(mine)
            stats["inherited"] += n
            stats["not inherited though the parent holds them"] += sum(m[0] in there for m in mine[n:])
            stats["forks' bytes"] += sum(len(m[5].encode()) for m in mine)
            stats["inherited bytes"] += sum(len(m[5].encode()) for m in mine[:n])
        v2.db.execute("INSERT INTO lineage VALUES (?,?,?,?)", (name(k), name(parent(k)) if k in kids else "", name(parent(k)) if n else None, upto))
        for m in mine[n:]:
            v2.ingest(name(k), *m)
        n_of[k] = n
    v2.db.execute("COMMIT")
    print(f"{len(kids)} forks of {len(parents)} parents, and {len(others)} other sessions, built in {time.time() - t:.1f} s")
    for w, n in stats.items():
        print(f"  {w}: {mb(n) if 'bytes' in w and n > 1e5 else n}")

    def check(label, of):
        whole = more = side = 0
        t = time.time()
        for k in of:
            view, want = v2.read(name(k)), [m[0] for m in before[k]]
            had = set(want)
            ids = iter([r[1] for r in view])
            # every line it showed, in that order, and the same conversation for claude to continue
            whole += all(i in ids for i in want) and conversation([r[1:4] for r in view]) == conversation([m[:3] for m in before[k]])
            extra = [r for r in view if r[1] not in had]
            more, side = more + len(extra), side + sum(r[2] for r in extra)
        print(f"{label}: {whole} of {len(of)} whole; lines of a parent's they did not show before: {more}, {side} of them a subagent's; {time.time() - t:.1f} s to check")

    again = lambda of: sum(v2.ingest(name(k), *m) for k in of for m in before[k])
    seqs = lambda of: [[(r[0], r[1]) for r in v2.read(name(k))] for k in of]
    check("inheriting", kids)
    first, alone = seqs(keep), seqs(others)
    t = time.time()
    print("  their lines sent again:", again(kids), f"stored, {1e6 * (time.time() - t) / sum(len(before[k]) for k in kids):.0f} us a line")
    check("then", kids)

    def case(label, act, of=keep):
        v2.db.execute("BEGIN")
        t = time.time()
        n = act()
        check(f"{label} ({n} lines given, {time.time() - t:.1f} s)", of)
        print("  the other sessions as they were:", seqs(others) == alone, "; theirs sent again:", again(others), "stored")
        if of is keep:
            print("  seqs as they were:", seqs(keep) == first, "; their lines sent again:", again(keep), "stored; the parents':", again(parents), "stored")
            check("  then", keep)
        v2.db.execute("ROLLBACK")
    # a line of the parent's that reached the hub after the fork, which a fork made from the node's own file holds too
    kid = next(k for k in keep if n_of[k])
    late = ("a-late-line", False, None, b"", "user", "{}")
    v2.db.execute("BEGIN")
    got = [v2.ingest(name(parent(kid)), *late), v2.ingest(name(kid), *late), v2.ingest(name(kid), *late)]
    print("a parent's line stored after the fork: stored for the parent, for the child, and for the child again:", got, "; the child reads it", sum(r[1] == "a-late-line" for r in v2.read(name(kid))), "time")
    v2.db.execute("ROLLBACK")
    case("control, parents deleted and nothing given", lambda: sum(v2.delete(name(p), give=False) for p in parents), list(keep))
    case("parents thinned", lambda: sum(v2.thin(name(p)) for p in parents))
    case("parents deleted, the eldest first", lambda: sum(v2.delete(name(p)) for p in parents))
    case("parents deleted, the youngest first", lambda: sum(v2.delete(name(p)) for p in reversed(parents)))
    case("parents thinned, then deleted", lambda: sum(v2.thin(name(p)) for p in parents) + sum(v2.delete(name(p)) for p in parents))

    big = max(kids, key=lambda k: n_of[k])

    def best(f):
        out = []
        for _ in range(7):
            t = time.time()
            f()
            out.append(1000 * (time.time() - t))
        return min(out)
    view = v2.read(name(big))
    mid = view[len(view) // 2][0]
    whole, page = best(lambda: v2.read(name(big))), best(lambda: v2.read(name(big), mid, 500))
    v2.db.execute("BEGIN")
    for p in reversed(descent(big)[1:]):
        v2.give(name(p))
    print(f"the longest fork, {len(view)} records {len(descent(big)) - 1} deep: whole {whole:.1f} ms, a page of 500 from its middle {page:.1f} ms; of its own copy {best(lambda: v2.read(name(big))):.1f} and {best(lambda: v2.read(name(big), mid, 500)):.1f} ms")
    v2.db.execute("ROLLBACK")


{"sizes": sizes, "forks": forks, "cases": cases, "differ": differ}[what]()
