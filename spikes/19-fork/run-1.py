#!/usr/bin/env python3
"""Where claude keeps the project memory, per kind of directory (P3). Every directory it could
mean holds a codeword of its own; a session in each kind of directory is asked for it."""
from concurrent.futures import ThreadPoolExecutor
from fork import *

rogue, ghost = places("memory")
SETUP = r"""
set -e; mkdir -p %(home)s/src; cd %(home)s/src
git() { command git -c user.name=x -c user.email=x@x -c init.defaultBranch=main -c commit.gpgsign=false "$@"; }
mkdir seed; cd seed; git init -q; mkdir -p sub/deep; echo hi > sub/deep/f; git add .; git commit -qm seed; cd ..
mkdir bare; git clone -q --bare seed bare/.bare; git -C bare/.bare worktree add -q ../main main     # as this repo is laid out
git clone -q --bare seed named.git; git -C named.git worktree add -q ../named-wt main               # a bare repo with a name of its own
git clone -q seed plain; git -C plain worktree add -q ../plain-wt -b wt                             # an ordinary repo and its worktree
mkdir -p none/inner
git clone -q seed super; cd super; git -c protocol.file.allow=always submodule add -q %(home)s/src/seed mod >/dev/null 2>&1; git commit -qm mod; cd ..
ln -s %(home)s/src/plain linked
"""
# directory a session runs in -> the directories claude could name the memory after
CASES = {
    "worktree of a bare repository (bare/main of bare/.bare)": ("bare/main", ["bare/main", "bare/.bare", "bare"]),
    "worktree of an ordinary repository": ("plain-wt", ["plain-wt", "plain", "plain/.git"]),
    "subdirectory of a repository": ("plain/sub/deep", ["plain/sub/deep", "plain", "plain/.git"]),
    "no repository": ("none/inner", ["none/inner", "none"]),
    "subdirectory of a bare repository's worktree": ("named-wt/sub/deep", ["named-wt/sub/deep", "named-wt", "named.git"]),
    "submodule": ("super/mod", ["super/mod", "super", "super/.git/modules/mod"]),
    "a symlink to a repository": ("linked", ["linked", "plain", "plain/.git"]),
}
Q = ("Answer from your context, using no tools, in exactly two lines: 1) the project codeword from your memory, or none; "
     "2) the full path of your persistent memory directory.")


def setup(p):
    r = p.sh(SETUP % {"home": p.home})
    assert r.returncode == 0, r.stderr
    words = {}
    for i, d in enumerate(sorted({c for _, cs in CASES.values() for c in cs})):
        w = f"WORD{chr(65 + i)}{i:02d}"
        words[w] = d
        mem = f"{p.cfg}/projects/{enc(p.home + '/src/' + d)}/memory"
        p.put(f"{mem}/MEMORY.md", f"- [Codeword](codeword.md): the project codeword is {w}\n")
        p.put(f"{mem}/codeword.md", f"The project codeword is {w}.\n")
    return words


def case(a):
    p, words, kind = a
    cwd = f"{p.home}/src/{CASES[kind][0]}"
    r = p.turn(cwd, Q)
    text = r.get("result") or json.dumps(r)[:300]
    found = [d for w, d in words.items() if w in text]
    git = p.sh(f"cd {cwd} && git rev-parse --path-format=absolute --git-common-dir --show-toplevel 2>&1 | head -2").stdout.split("\n")
    return {"machine": p.name, "kind": kind, "cwd": CASES[kind][0], "memory_of": found,
            "path_said": text.split("\n")[-1].replace(p.root, "$R").replace(enc(p.root), "$R"),
            "git_common_dir": git[0].replace(p.root, "$R"), "toplevel": (git[1] if len(git) > 1 else "").replace(p.root, "$R")}


todo = []
for p, kinds in ((rogue, list(CASES)), (ghost, list(CASES)[:4])):
    w = setup(p)
    todo += [(p, w, k) for k in kinds]
with ThreadPoolExecutor(4) as ex:
    rows = list(ex.map(case, todo))
for r in rows:
    print(json.dumps(r))
