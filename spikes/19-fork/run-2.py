#!/usr/bin/env python3
"""A source cut inside its turn (P1), and paths moved inside thinking (P2).
MID=<pickle> and THINK=<pickle> reuse the sources an earlier start made."""
import pickle
from concurrent.futures import ThreadPoolExecutor
from fork import *

rogue, ghost = places("cut")
HOMES = {"rogue": os.environ["HOME"], "ghost001": os.path.dirname(os.path.dirname(ghost.root))}


def source(var, make):
    if var in os.environ:
        return pickle.load(open(os.environ[var], "rb"))
    s = make()
    pickle.dump(s, open(f"{rogue.root}/{var}.pkl", "wb"))
    return s


def mid():
    """On rogue: two Bash calls in one message, one of them slow; every state of the transcript."""
    cwd, sid = f"{rogue.home}/src/proj", new_id()
    project(rogue, cwd, "from rogue")
    _, states = watch(rogue, cwd, sid, "--session-id", sid, "--allowedTools", "Bash", "--thinking-display", "summarized",
        "Remember the word ORCHID. Work out first, in your thinking, which absolute path note.txt has and which other files could sit "
        "beside it, spelling every absolute path out in full while you think. Then, in one message, make two Bash calls: `cat <the "
        "absolute path of note.txt>` and `sleep 12; echo LATE-9`. When both are back, reply with just: ok")
    return rogue, ghost, cwd, sid, states


def think():
    """On ghost001, where paths are short enough for the summary of the thinking to quote one."""
    cwd, sid = f"{ghost.home}/app0", new_id()
    project(ghost, cwd, "from ghost")
    ghost.turn(cwd, "--session-id", sid, "--allowedTools", "Bash", "--thinking-display", "summarized",
        f"Remember the word ORCHID. A puzzle: a build must run in exactly one of {cwd}, {ghost.home}/lib, {ghost.home}/old/app0. Rules: it is "
        "not the shortest path, or else it is the directory you are working in; it holds a note.txt if its path has no `old` in it. Reason "
        "about each candidate by its absolute path, then run `sleep 4; echo LATE-9` with Bash, then reply with just: ok")
    return rogue, ghost, cwd, sid, ghost.get(ghost.transcript(cwd, sid))


def cut(text, stop):
    """The transcript up to and with its last line for which stop(shape) holds first."""
    lines = text.splitlines()
    n = next(i for i, s in enumerate(shape(text)) if stop(s))
    return "\n".join(lines[: n + 1]) + "\n"


def thinking(text, change):
    out = []
    for l in text.splitlines():
        d = json.loads(l)
        if d.get("type") == "assistant":
            for b in d["message"]["content"]:
                if b["type"] == "thinking":
                    change(b)
        out.append(dumps(d))
    return "\n".join(out) + "\n"


def flip(b):
    s = b["signature"]
    b["signature"] = s[:200] + ("A" if s[200] != "A" else "B") + s[201:]


def replace(b):
    b["thinking"] = "I am thinking about something else altogether."


Q = ("Use no tools. Answer in exactly four lines: 1) the working directory your environment names; 2) the platform it names; 3) the word I asked "
     "you to remember; 4) for each Bash call you made before this message, the command and the output you got, or `no result`.")


def case(a):
    name, text, frm, to, cwd, mode = a
    src = next(json.loads(l)["cwd"] for l in text.splitlines() if '"cwd"' in l)
    sid = new_id()
    # the scratch homes, and the machines' own
    mv = moves(src, cwd, frm.home, to.home)
    if HOMES[frm.name] != HOMES[to.name]:
        mv.append((HOMES[frm.name], HOMES[to.name]))
    made = fork(text, mv, sid, paths=mode)
    think = lambda t: [b["thinking"] for l in t.splitlines() if '"thinking"' in l and json.loads(l)["type"] == "assistant" for b in json.loads(l)["message"]["content"] if b["type"] == "thinking"]
    project(to, cwd, "here")
    path = to.transcript(cwd, sid)
    to.put(path, made)
    r = to.turn(cwd, "--resume", sid, Q)
    after = to.get(path)
    added = [json.loads(l) for l in after[len(made):].splitlines()]
    notes = [str(d["message"]["content"])[:260] for d in added if d.get("type") == "user"]
    row = {"case": name, "from": frm.name, "to": to.name, "paths": mode, "ends_on": shape(made)[-1],
           "thinking_changed": think(made) != think("\n".join(hub_lines(text))), "error": r.get("is_error", True) and (r.get("api_error_status") or r.get("error") or True),
           "answer": (r.get("result") or str(r))[:600].replace(to.root, "$R"), "added": [s for s in shape(after[len(made):]) if s.split("[")[0].split(":")[0].split("/")[0] in ("user", "assistant", "system")],
           "user_lines_added": notes}
    return row, after


if __name__ == "__main__":
    msrc, _, _, _, states = source("MID", mid)
    states = [s for s in states if hub_lines(s[1])]
    _, gsrc, _, _, tsrc = source("THINK", think)
    at = lambda f: next(t for _, t in states if f(shape("\n".join(hub_lines(t)))))
    pend = at(lambda s: s[-1] == "assistant[tool_use]")
    one = at(lambda s: s[-1] == "user[tool_result]")
    both = [t for _, t in states if shape("\n".join(hub_lines(t))).count("user[tool_result]") == 2][0]
    prompt = at(lambda s: "user[text]" in s)
    tmid = cut(tsrc, lambda s: s == "assistant[tool_use]")
    R, G = lambda n: f"{rogue.home}/work/{n}", lambda n: f"{ghost.home}/work/{n}"
    todo = [
        ("two calls, no result", pend, msrc, rogue, R("m1"), "text"),
        ("two calls, one result", one, msrc, rogue, R("m2"), "text"),
        ("both results, no answer", both, msrc, rogue, R("m3"), "text"),
        ("a prompt with no answer", prompt, msrc, rogue, R("m4"), "text"),
        ("two calls, no result", pend, msrc, ghost, G("m1"), "text"),
        ("thinking, turn finished", tsrc, gsrc, rogue, R("t1"), "text"),
        ("thinking, turn finished", tsrc, gsrc, rogue, R("t2"), "fields"),
        ("thinking, turn cut at its call", tmid, gsrc, rogue, R("t3"), "text"),
        ("thinking, turn cut at its call", tmid, gsrc, rogue, R("t4"), "fields"),
        ("control: text of thinking replaced, cut", thinking(tmid, replace), gsrc, rogue, R("t5"), "fields"),
        ("control: signature altered, cut", thinking(tmid, flip), gsrc, rogue, R("t6"), "fields"),
    ]
    with ThreadPoolExecutor(4) as ex:
        rows = list(ex.map(case, todo))
    rows.append(case(("back: two calls, no result", rows[4][1], ghost, rogue, R("m1-back"), "text")))
    pickle.dump((rogue, ghost, rows), open(f"{rogue.root}/rows.pkl", "wb"))
    for r, _ in rows:
        print(json.dumps(r))
