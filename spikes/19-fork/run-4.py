#!/usr/bin/env python3
"""The session id in the copied lines (P4), claude's own fork, and what becomes of thinking when
nothing before it changed, all in the source's own directory; and thinking on Opus. MID=<pickle>
is run 2's source on rogue."""
import pickle
from concurrent.futures import ThreadPoolExecutor
from fork import *
import importlib
r2 = importlib.import_module("run-2")

rogue, _, cwd, sid0, states = pickle.load(open(os.environ["MID"], "rb"))
text = states[-1][1]
Q = "Use no tools. Reply with just the word I asked you to remember."


def finish(name, sid, r, model="haiku", at=cwd):
    after = rogue.get(rogue.transcript(at, sid))
    L = [json.loads(l) for l in after.splitlines()]
    drops = [d["attachment"]["type"] + ":" + str((d["attachment"].get("newlyDropped") or {}).get("reason")) for d in L if (d.get("attachment") or {}).get("type", "").startswith("thinking")]
    kept = [d for d in L if d.get("uuid")]
    return {"case": name, "id": sid, "is_error": r.get("is_error"), "answer": r.get("result") or str(r)[:300], "thinking": drops,
            "requests": sum(d["type"] == "api-request" for d in L), "lines_of_old_id": sum(d.get("sessionId") == sid0 for d in kept), "lines": len(kept),
            "forkedFrom": sum("forkedFrom" in d for d in kept), "first_line_keys_added": sorted(set(kept[0]) - set(json.loads(hub_lines(text)[0])))}


def made(name, src, ids, model="haiku", at=cwd, paths="none", mv=()):
    sid = new_id()
    rogue.put(rogue.transcript(at, sid), fork(src, list(mv), sid, paths=paths, ids=ids))
    return finish(name, sid, rogue.turn(at, "--resume", sid, Q, model=model), model, at)


def native():
    sid = new_id()
    return finish("claude's own --fork-session", sid, rogue.turn(cwd, "--resume", sid0, "--fork-session", "--session-id", sid, Q))


def opus():
    a, b, sid = f"{rogue.home}/src/opus", f"{rogue.home}/work/opus", new_id()
    project(rogue, a, "a"), project(rogue, b, "b")
    rogue.turn(a, "--session-id", sid, "--allowedTools", "Bash", "--thinking-display", "summarized",
        "Remember the word ORCHID. Think through whether 1009 is prime, trying each prime divisor, then run `echo LATE-9` with Bash, then reply with just: yes or no", model="opus")
    src = rogue.get(rogue.transcript(a, sid))
    n = sum(b["type"] == "thinking" for l in src.splitlines() if json.loads(l)["type"] == "assistant" for b in json.loads(l)["message"]["content"])
    row = made(f"Opus, moved to another directory, text of its {n} thinking blocks altered", r2.thinking(src, r2.replace), "old", "opus", b, "text", moves(a, b, "", ""))
    row["model"] = [json.loads(l)["message"]["model"] for l in src.splitlines() if json.loads(l)["type"] == "assistant"][0]
    return row


with ThreadPoolExecutor(4) as ex:
    fs = [ex.submit(made, "same directory, lines of the old id (today)", text, "old"),
          ex.submit(made, "same directory, the new id with forkedFrom", text, "link"),
          ex.submit(native),
          ex.submit(made, "same directory, text of the thinking altered", r2.thinking(text, r2.replace), "old"),
          ex.submit(opus)]
    rows = [f.result() for f in fs]
for r in rows:
    print(json.dumps(r))
