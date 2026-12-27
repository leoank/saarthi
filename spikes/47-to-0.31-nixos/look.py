#!/usr/bin/env python3
"""look.py: what is on a machine, for the steps to compare. `record <file>` keeps the rows that no change may touch, `lost <file>`
says which of them are gone, `lines` each session's lines at the hub, `transcripts` those on this machine, and `away` writes down
each time that the hub did not answer."""
import glob, hashlib, json, os, socket, sqlite3, sys, time

DB = "/srv/saarthi/hub.db"
KEPT = {"people": "name, role", "tokens": "id, kind, name, person, hash, bootstrap", "accounts": "name, person", "policies": "id, text", "label_rules": "*", "launches": "*",
        "deleted_sessions": "*", "sent_prompts": "*", "given": "*"}


def rows(sql):
    db = sqlite3.connect(f"file:{DB}?mode=ro", uri=True, timeout=20)
    try:
        return db.execute(sql).fetchall()
    finally:
        db.close()


def record():
    has = {r[0] for r in rows("SELECT name FROM sqlite_master WHERE type = 'table'")}
    out = {t: sorted({repr(r) for r in rows(f"SELECT {c} FROM {t}")}) for t, c in KEPT.items() if t in has}
    out["records"] = [f"{i} {k} {n} {hashlib.sha256(b).hexdigest()}" for i, k, n, b in rows("SELECT id, kind, name, body FROM records")]
    out["events"] = [repr(r) for r in rows("SELECT * FROM events")]
    out["requests"] = [repr(r) for r in rows("SELECT id, node_id, session_id, kind, tool, input, created_ms FROM requests")]
    out["usage"] = [repr(r) for r in rows("SELECT session_id, message_id, output, copy FROM usage_messages")]
    out["sessions"] = [repr(r) for r in rows("SELECT id, node_id, harness_session, launched_by, started_ms FROM sessions WHERE harness <> ''")]
    return out


def lines():
    out = {}
    for sid, h, parent in rows("SELECT id, harness_session, parent_id FROM sessions"):
        got = rows(f"SELECT r.name FROM records r JOIN sessions s ON s.n = r.id >> 32 WHERE r.kind = 1 AND s.id = '{sid}' ORDER BY r.id")
        out[sid] = {"harness": h, "forked": bool(parent), "lines": [r[0] for r in got]}
    return out


def transcripts():
    out = {}
    for config in ["/home/ank/.claude", *glob.glob("/home/ank/.local/state/saarthi/sandbox/s/*/claude")]:
        for f in glob.glob(f"{config}/projects/*/*.jsonl"):
            h = os.path.basename(f)[:-6]
            said = [json.loads(l) for l in open(f)]
            out[h] = [l["uuid"] for l in said if l.get("sessionId") == h and l.get("uuid")]
    return out


def away():
    since = None
    while True:
        try:
            socket.create_connection(("127.0.0.1", 7700), 1).close()
            if since:
                with open("/run/away", "a") as f:
                    f.write(f"{time.time() - since:.2f}\n")
            since = None
        except OSError:
            since = since or time.time()
        time.sleep(.02)


what = sys.argv[1]
if what == "record":
    json.dump(record(), open(sys.argv[2], "w"))
elif what == "lost":
    was, now = json.load(open(sys.argv[2])), record()
    lost = {t: sorted(set(r) - set(now.get(t, []))) for t, r in was.items()}
    print(json.dumps({t: [len(r), r[0][:300]] for t, r in lost.items() if r}))
elif what == "away":
    away()
else:
    print(json.dumps({"lines": lines, "transcripts": transcripts}[what]()))
