#!/usr/bin/env python3
"""A made v1 hub database for what a real one may not hold: made.py <new db>. The hub's own migrations, then
a long session with subagents' lines and a rewound branch, forks of it at its end and in the middle, moved to
another directory, a fork of a fork, ten forks of one point, a parent already thinned and one not held."""
import glob, json, os, sqlite3, sys, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
db = sqlite3.connect(sys.argv[1])
for f in sorted(glob.glob(f"{HERE}/../../crates/hub/migrations/*.sql")):
    db.executescript(open(f).read())
seq = [1_000_000]
db.execute("INSERT INTO nodes (id, name, version, first_seen_ms, last_seen_ms) VALUES ('n1','one','0',1,1),('n2','two','0',1,1)")


def put(node, sid, lines):
    for d in lines:
        seq[0] += 1
        db.execute("INSERT INTO events VALUES (?,?,?,?,?,?,?,?) ON CONFLICT DO NOTHING",
                   (node, seq[0], sid, 1, "EVENT_SOURCE_TRANSCRIPT", d["type"], json.dumps(d), d.get("uuid")))


def session(node, sid, cwd, parent=""):
    db.execute("INSERT INTO sessions (node_id,id,harness,cwd,transcript_path,launch,pid,account_label,status,started_ms,ended_ms,parent_id)"
               " VALUES (?,?,'claude',?,'','',1,'','',1,2,?)", (node, sid, cwd, parent))


def talk(sid, cwd, n, after, tag):
    out = []
    for i in range(n):
        u, a = str(uuid.uuid4()), str(uuid.uuid4())
        out.append({"type": "user", "uuid": u, "parentUuid": after, "sessionId": sid, "cwd": cwd, "message": {"content": f"{tag} prompt {i} in {cwd}"}})
        out.append({"type": "assistant", "uuid": a, "parentUuid": u, "sessionId": sid, "cwd": cwd,
                    "message": {"id": f"m-{a}", "model": "x", "usage": {"output_tokens": 1}, "content": [{"type": "text", "text": "x" * 1500}]}})
        after = a
        if i % 10 == 5:  # a subagent's line, which a fork leaves out
            out.append({"type": "assistant", "uuid": str(uuid.uuid4()), "parentUuid": None, "isSidechain": True, "sessionId": sid, "message": {"content": []}})
    return out


def copy(lines, frm="", to=""):
    return [json.loads(json.dumps(d).replace(frm, to) if frm else json.dumps(d)) for d in lines if not d.get("isSidechain")]


def fork(node, sid, cwd, parent, copied, turns):
    put(node, sid, copied + talk(sid, cwd, turns, copied[-1]["uuid"], sid)), session(node, sid, cwd, parent)


P = talk("P", "/a", int(os.environ.get("TURNS", 2000)), None, "P")
rewound = talk("P", "/a", 5, P[9]["uuid"], "rewound")  # a branch from an early line: the last seen
whole = P + rewound
put("n1", "P", whole), session("n1", "P", "/a")
C = copy(whole, '"/a"', '"/b"')
own = talk("C", "/b", 3, C[-1]["uuid"], "C")
put("n2", "C", C + own), session("n2", "C", "/b", "P")          # onto another machine, its paths moved
fork("n1", "M", "/a", "P", copy(P[: len(P) // 2]), 3)          # in the middle
fork("n1", "G", "/b", "C", copy(C + own), 2)                   # a fork of a fork
fork("n1", "E", "/b", "C", copy((C + own)[:40]), 2)            # of the part C inherits
for k in range(10):
    fork("n1", f"T{k}", "/a", "P", copy(whole), 1)             # ten of one point
Q = talk("Q", "/a", 60, None, "Q")
fork("n1", "QC", "/a", "Q", copy(Q), 1)
put("n1", "Q", [d for d in Q if d["type"] == "user"][:20]), session("n1", "Q", "/a")  # thinned before this
put("n1", "O", copy(Q)[:30]), session("n1", "O", "/a", "GONE")  # a parent the hub does not have
db.commit()
