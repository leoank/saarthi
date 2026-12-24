#!/usr/bin/env python3
"""A session in a worktree of a bare repository, rewound (P5) and then compacted, forked on
rogue, onto ghost001 (twice into one directory) and from there back (P6), with today's rules
and with the variants run 2 suggested. SRC=<pickle> reuses an earlier start's source."""
import pickle
from concurrent.futures import ThreadPoolExecutor
from fork import *

rogue, ghost = places("fork")
SETUP = f"""
set -e; mkdir -p %(home)s/src; cd %(home)s/src
mkdir seed; cd seed; {GIT} init -q; echo hi > note.txt; {GIT} add .; {GIT} commit -qm seed; cd ..
mkdir bare; git clone -q --bare seed bare/.bare; git -C bare/.bare worktree add -q ../main main
for n in one two three; do git clone -q seed $n; git -C $n worktree add -q ../$n-wt -b wt; done
"""
for p in (rogue, ghost):
    r = p.sh(SETUP % {"home": p.home})
    assert r.returncode == 0, r.stderr


def memory(p, root, word):
    p.put(f"{p.cfg}/projects/{enc(root)}/memory/MEMORY.md", f"- [Codeword](codeword.md): the project codeword is {word}\n")


def source():
    p, cwd, sid = rogue, f"{rogue.home}/src/bare/main", new_id()
    memory(p, f"{p.home}/src/bare/.bare", "LANTERN")
    path = p.transcript(cwd, sid)
    say = lambda w: f"Remember the word {w} as well as any before it. Reply with just: ok"
    p.turn(cwd, "--session-id", sid, say("ORCHID"))
    back_to = [json.loads(l)["uuid"] for l in p.get(path).splitlines() if json.loads(l).get("type") == "assistant"][-1]
    p.turn(cwd, "--resume", sid, say("WALNUT"))
    p.turn(cwd, "--resume", sid, "--resume-session-at", back_to, say("COPPER"))
    rewound = p.get(path)
    c = p.turn(cwd, "--resume", sid, "/compact")
    p.turn(cwd, "--resume", sid, say("MARBLE"))
    return p, cwd, f"{p.home}/src/bare/.bare", sid, rewound, p.get(path), c.get("result")


if "SRC" in os.environ:
    src = pickle.load(open(os.environ["SRC"], "rb"))
else:
    src = source()
    pickle.dump(src, open(f"{rogue.root}/source.pkl", "wb"))
frm, cwd, memroot, sid0, rewound, compacted, _ = src

Q = ("Use no tools. Answer in exactly five lines: 1) the working directory your environment names; 2) the platform your machine runs now; 3) every word I "
     "asked you to remember, in order; 4) the project codeword from your memory, or none; 5) the full path of your persistent memory directory.")


def case(name, text, frm, cwd, memroot, to, tdir, troot, paths, encoded, drop, mem):
    """mem: where the memory was put, `rule` (named after the repository) or `cwd` (today)."""
    sid, tcwd, tmem = new_id(), f"{to.home}/src/{tdir}", f"{to.home}/src/{troot}"
    mv = moves(cwd, tcwd, frm.home, to.home)
    if encoded:
        mv += [(enc(memroot), enc(tmem)), (enc(cwd), enc(tcwd))]
        mv.sort(key=lambda x: -len(x[0]))
    made = fork(text, mv, sid, paths=paths, drop=drop)
    memory(to, tmem if mem == "rule" else tcwd, f"CARRIED{to.name.upper()}")
    path = to.transcript(tcwd, sid)
    to.put(path, made)
    r = to.turn(tcwd, "--resume", sid, Q)
    after = to.get(path)
    L = [json.loads(l) for l in after.splitlines()]
    sent = {m for d in L if d["type"] == "api-request-shape" for x in d["shape"]["system"] for m in re.findall(r"[^\s`\"]*/projects/([^\s`\"/]*)/memory", x["text"])}
    names = {enc(memroot): "the source's", enc(tmem): "the target's (rule)", enc(tcwd): "the target's cwd"}
    row = {"case": name, "to": f"{to.name}:{tdir}", "paths": paths, "encoded_moved": encoded, "dropped": list(drop), "memory_put": mem,
           "is_error": r.get("is_error"), "answer": (r.get("result") or str(r))[:900].replace(to.root, "$R").replace(enc(to.root), "$R").replace(enc(frm.root), "$FROM"),
           "system_prompt_names_memory_of": [names.get(s, s) for s in sent],
           "thinking": [d["attachment"]["type"] + ":" + str((d["attachment"].get("newlyDropped") or {}).get("reason")) for d in L if (d.get("attachment") or {}).get("type", "").startswith("thinking")]}
    return row, after, to, tcwd, tmem


if __name__ == "__main__":
    both = ("prompt_snapshot", "environment")
    a = (frm, cwd, memroot)
    first = [
        ("rewound, as today", rewound, *a, rogue, "one-wt", "one", "text", False, (), "cwd"),
        ("rewound, encoded name moved", rewound, *a, ghost, "one-wt", "one", "fields", True, (), "rule"),
        ("rewound, twin in the same directory", rewound, *a, ghost, "one-wt", "one", "fields", True, both, "rule"),
        ("compacted, as today", compacted, *a, rogue, "two-wt", "two", "text", False, (), "cwd"),
        ("compacted, prompt and environment dropped", compacted, *a, ghost, "two-wt", "two", "fields", True, both, "rule"),
    ]
    with ThreadPoolExecutor(4) as ex:
        rows = list(ex.map(lambda c: case(*c), first))
        back = [("back: " + rows[1][0]["case"], rows[1][1], *rows[1][2:], rogue, "three-wt", "three", "fields", True, (), "rule"),
                ("back: " + rows[4][0]["case"], rows[4][1], *rows[4][2:], rogue, "three-wt", "three", "fields", True, both, "rule")]
        rows += list(ex.map(lambda c: case(*c), back))
    pickle.dump(rows, open(f"{rogue.root}/rows.pkl", "wb"))
    for r in rows:
        print(json.dumps(r[0]))
