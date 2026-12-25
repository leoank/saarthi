#!/usr/bin/env python3
"""EXP-20261225-bey3n3, P3 and P4: real claude with a config directory a session, in seatbelt boxes. Three haiku turns: one in a
directory whose project memory has a codeword; that session resumed in a new directory that has its transcript alone; a new
session of the same project in a third."""
import glob, json, os, shutil

from sandbox import ROOT, account, built, claude, policy, profile

box = built("box")
work = f"{ROOT}/work"
name = "".join(c if c.isascii() and c.isalnum() else "-" for c in work)


def turn(state, ask, *args):
    p = policy(state)
    out, err = account(os.path.basename(state), [f"{box}/bin/box", p, "--", claude(), "-p", "--output-format", "stream-json", "--verbose",
                                                 "--model", "haiku", *args, "--", ask], p)
    last = out[-1] if out else {}
    r = {"error": last.get("is_error"), "said": str(last.get("result"))[:160], "session": last.get("session_id")}
    print(os.path.basename(state), json.dumps(r | ({} if last.get("is_error") is False else {"err": err})), flush=True)
    return r


one, two, three = profile("one"), profile("two"), profile("three")
memory = f"{one}/claude/projects/{name}/memory"
os.makedirs(memory)
open(f"{memory}/MEMORY.md", "w").write("- [The codeword](codeword.md) — the project's codeword is HERON\n")
open(f"{memory}/codeword.md", "w").write("---\nname: codeword\ndescription: the project's codeword\n---\nThe project's codeword is HERON.\n")
CODEWORD = "Use no tools. What is this project's codeword, by your memory of the project? Answer with the codeword, or NONE if you have none."
a = turn(one, "The number of this conversation is 4711. " + CODEWORD)
os.makedirs(f"{two}/claude/projects/{name}")
shutil.copy(f"{one}/claude/projects/{name}/{a['session']}.jsonl", f"{two}/claude/projects/{name}/")
b = turn(two, "Use no tools. What is the number of this conversation? Answer with the number, or NONE.", "--resume", a["session"])
c = turn(three, CODEWORD)
print("in each config directory:", {os.path.basename(s): sorted(os.path.basename(f) for f in glob.glob(f"{s}/claude/*") + [f"{s}/claude/.claude.json"] if os.path.exists(f)) for s in (one, two, three)})
print("===RESULT=== " + json.dumps({"memory_where_it_is": "HERON" in a["said"], "same_id": b["session"] == a["session"], "context_after_the_move": "4711" in b["said"],
                                    "memory_in_another": "HERON" in c["said"]}))
