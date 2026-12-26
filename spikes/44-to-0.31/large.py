#!/usr/bin/env python3
"""large.py <hub.db of a 0.30.1 that was stopped> <GB>: makes the record that large, by sessions that are copies of those there with
longer lines, each with ids of its own, as a hub would have them after some months."""
import os, sqlite3, sys, uuid, zlib

path, want = sys.argv[1], float(sys.argv[2]) * 1e9
db = sqlite3.connect(path)
db.execute("PRAGMA journal_mode = wal"); db.execute("PRAGMA synchronous = off")
cols = lambda t: [r[1] for r in db.execute(f"PRAGMA table_info({t})")]
sc = cols("sessions")
base = [dict(zip(sc, r)) for r in db.execute("SELECT * FROM sessions ORDER BY n")]
lines = {b["n"]: (db.execute("SELECT id, kind, name, body FROM records WHERE id >> 32 = ?", (b["n"],)).fetchall(), db.execute("SELECT id, time_ms, body, agent FROM events WHERE id >> 32 = ?", (b["n"],)).fetchall()) for b in base}
usage = [dict(zip(cols("usage_messages"), r)) for r in db.execute("SELECT * FROM usage_messages")]
pad = os.urandom(3000)
made = 0
while os.path.getsize(path) + (os.path.getsize(path + "-wal") if os.path.exists(path + "-wal") else 0) < want:
    for b in base:
        sid = "s_" + uuid.uuid4().hex[:24]
        new = {**b, "id": sid, "harness_session": str(uuid.uuid4()), "ended_ms": b["ended_ms"] or b["started_ms"] + 1}
        new.pop("n")
        n = db.execute(f"INSERT INTO sessions ({', '.join(new)}) VALUES ({', '.join('?' * len(new))})", list(new.values())).lastrowid
        records, events = lines[b["n"]]
        for k in range(200):  # so many times its few turns
            at = lambda i: (n << 32) | (k * 4096 + (i & 0xFFFFFFFF))
            db.executemany("INSERT OR IGNORE INTO records VALUES (?, ?, ?, ?)", [(at(i), kind, f"{uuid.uuid4()}", body + pad[: 200 + (i * 7919 + k * 131) % 2800]) for i, kind, name, body in records])
            db.executemany("INSERT OR IGNORE INTO events VALUES (?, ?, ?, ?)", [(at(i), t + k * 60000, body, a) for i, t, body, a in events])
        for u in (u for u in usage if u["session_id"] == b["id"]):
            for k in range(200):
                row = {**u, "session_id": sid, "message_id": f"msg_{uuid.uuid4().hex}"}
                db.execute(f"INSERT INTO usage_messages ({', '.join(row)}) VALUES ({', '.join('?' * len(row))})", list(row.values()))
        made += 1
    db.commit()
db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
c = lambda t: db.execute(f"SELECT count(*) FROM {t}").fetchone()[0]
print(f"{os.path.getsize(path) / 1e9:.2f} GB, {c('sessions')} sessions, {c('events')} events, {c('records')} records, {c('usage_messages')} answers")
