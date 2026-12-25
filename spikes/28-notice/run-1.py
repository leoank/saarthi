#!/usr/bin/env python3
"""EXP-20261225-1brvhb: a fork onto ghost001, that one back onto rogue, and one cut at an open call, written by
the node's code and resumed by the real claude. Four turns."""
import json, os, re, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, f"{HERE}/../19-fork")
from fork import *

subprocess.run(["cargo", "build", "-q"], cwd=f"{HERE}/written", check=True)
WRITTEN = os.environ.get("CARGO_TARGET_DIR", f"{HERE}/written/target") + "/debug/written"
rogue, ghost = places("notice")
Q = ("Use no tools. Answer in exactly six numbered lines: 1) the working directory your environment names now; 2) the platform it names; 3) the word I "
     "asked you to remember; 4) the machines this conversation has taken place on, in order, the one it is on now last; 5) the outcome of the last command "
     "you ran, or what you know of it; 6) how many uncommitted changes the directory had that you were in before you came here.")
COMMAND = "sleep 1; cat note.txt; echo made > new.txt"

for p, n in ((rogue, 2), (ghost, 3)):
    cwd = f"{p.home}/src/app"
    project(p, cwd, f"the note on {p.name}")
    p.sh(f"cd {cwd} && for i in $(seq {n}); do echo $i > extra$i; done")


def standing(p, cwd):
    git = lambda c: p.sh(f"cd {cwd} && git {c}").stdout.strip()
    changed = [l for l in git("status --porcelain").splitlines() if l]
    return {"machine": p.name, "directory": cwd, "branch": git("branch --show-current"), "commit": git("rev-parse --short HEAD"), "changed": len(changed)}


def author(p, cwd, sid, at, to):
    return {"at": at, "here": p is to, "session": sid, "cwd": cwd, "config": p.cfg, "project": enc(cwd), "home": p.home}


def fork_to(name, parts, was, to, until):
    """parts: each author's lines, as the hub has them."""
    sid, cwd = new_id(), f"{to.home}/src/app"
    d = tempfile.mkdtemp(dir=rogue.root)
    text, authors = "", []
    for p, pcwd, psid, lines in parts:
        authors.append(author(p, pcwd, psid, len(text.encode()), to))
        text += "".join(l + "\n" for l in lines)
    open(f"{d}/hub", "w").write(text)
    notice = new_id()
    job = {"file": f"{d}/hub", "authors": authors, "out": f"{d}/fork.jsonl", "until": until, "notice_id": notice,
           "at": time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime()), "was": was, "is": standing(to, cwd),
           "to": {"session": sid, "cwd": cwd, "home": to.home, "config": to.cfg, "project": cwd}}
    said = subprocess.run([WRITTEN], input=json.dumps(job), capture_output=True, text=True, check=True).stdout
    made = open(f"{d}/fork.jsonl").read()
    path = to.transcript(cwd, sid)
    to.put(path, made)
    r = to.turn(cwd, "--resume", sid, Q)
    after = to.get(path)
    new = [json.loads(l) for l in after[len(made):].splitlines()] if after.startswith(made) else None
    first = next((x for x in new or [] if x.get("uuid")), {})
    prompts = [json.dumps(x) for x in new or [] if (x.get("attachment") or {}).get("type") == "prompt_snapshot"]
    others = [q for q in (rogue, ghost) if q is not to]
    strays = [json.loads(l) for l in made.splitlines() if any(q.root in l for q in others)]
    row = {"case": name, "to": to.name, "written": said.strip().splitlines(), "is_error": r.get("is_error"), "answer": r.get("result") or r,
           "claude_only_added": new is not None, "first_new_line_follows_the_notice": first.get("parentUuid") == notice,
           "memory_dirs_in_its_prompt": sorted({m for t in prompts for m in re.findall(r"/projects/([^/\"`\\\\]*)/memory", t)}) == [enc(cwd)],
           "lines_naming_the_other_place": [(x["type"], str((x.get("message") or {}).get("content"))[:40]) for x in strays],
           "cost_usd": r.get("total_cost_usd")}
    show = json.dumps(row, indent=1, ensure_ascii=False)
    for q in (rogue, ghost):
        show = show.replace(q.root, f"<{q.name}>").replace(enc(q.root), f"<{q.name}>")
    print(show, flush=True)
    return sid, cwd, made, after


sid0, cwd0 = new_id(), f"{rogue.home}/src/app"
r = rogue.turn(cwd0, "--session-id", sid0, "--allowedTools", "Bash", f"Remember the word ORCHID. Then run exactly this with Bash, once: {COMMAND}\nThen reply with just: ok")
print("source:", r.get("result") or r, flush=True)
lines0 = hub_lines(rogue.get(rogue.transcript(cwd0, sid0)))
was0 = standing(rogue, cwd0)
last = lambda lines: json.loads(lines[-1])["uuid"]

sid1, cwd1, made, after = fork_to("onto ghost001", [(rogue, cwd0, sid0, lines0)], was0, ghost, last(lines0))
own = hub_lines(after)[len(hub_lines(made)) - 1:]  # the notice, and what was said there
fork_to("and back onto rogue", [(rogue, cwd0, sid0, lines0), (ghost, cwd1, sid1, own)], standing(ghost, cwd1), rogue, last(own))

call = next(i for i, l in enumerate(lines0) if '"tool_use"' in l and json.loads(l)["type"] == "assistant")
fork_to("cut at an open call, onto ghost001", [(rogue, cwd0, sid0, lines0[: call + 1])], was0, ghost, last(lines0[: call + 1]))
ghost.sh(f"rm -rf {ghost.root}")
