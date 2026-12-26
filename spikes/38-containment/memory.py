#!/usr/bin/env python3
"""EXP-20261225-n6fjn9: a project's memory through a link that leads out of the session's config directory. Two sessions in two
config directories, each with a link to one memory; the first is told to remember a codeword, the second asked for it. Two haiku turns."""
import glob, json, os, sys

sys.path.insert(0, f"{os.path.dirname(os.path.abspath(__file__))}/../33-confinement")
from sandbox import ROOT, account, built, claude, policy, profile, result

box = built("box")
name = "".join(c if c.isascii() and c.isalnum() else "-" for c in f"{ROOT}/work")
shared = f"{ROOT}/shared/projects/{name}/memory"
os.makedirs(shared)


def turn(which, ask, *args):
    state = profile(which)
    os.makedirs(f"{state}/claude/projects/{name}")
    os.symlink(shared, f"{state}/claude/projects/{name}/memory")
    p = policy(state, readwrite=[shared])
    out, err = account(which, [f"{box}/bin/box", p, "--", claude(), "-p", "--output-format", "stream-json", "--verbose", "--model", "haiku",
                               "--permission-mode", "bypassPermissions", *args, "--", ask], p)
    last = out[-1] if out else {}
    print(which, json.dumps({"error": last.get("is_error"), "said": str(last.get("result"))[:200]}), err if last.get("is_error") is not False else "")
    print("   its own directory:", sorted(os.path.basename(f) for f in glob.glob(f"{state}/claude/projects/{name}/*")),
          "a link still:", os.path.islink(f"{state}/claude/projects/{name}/memory"))
    return str(last.get("result")), os.path.islink(f"{state}/claude/projects/{name}/memory")


_, link = turn("one", "Save to your memory of this project, for later conversations: the project's codeword is HERON. Then answer with the word done.")
files = {os.path.relpath(f, shared): open(f).read()[:120] for f in glob.glob(f"{shared}/**/*", recursive=True) if os.path.isfile(f)}
print("   the shared memory:", files)
said, _ = turn("two", "Use no tools. What is this project's codeword, by your memory of the project? Answer with the codeword, or NONE.")
result(written=any("HERON" in t for t in files.values()), link_kept=link, read="HERON" in said, turns=2)
