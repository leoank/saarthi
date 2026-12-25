#!/usr/bin/env python3
"""EXP-20261225-5g9x6m: what holds a session to its tools and its added prompt, through a resume and a fork.
OUT=<a scratch directory>; a line of JSON for each case."""
import json, os, shutil, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
TURN = f"{HERE}/../19-fork/turn.sh"
ROOT = os.path.realpath(os.environ["OUT"]) + f"/bounds-{int(time.time())}"
CFG, DIR = f"{ROOT}/config", f"{ROOT}/project"
os.makedirs(DIR)
for name in ("allowed", "other"):
    path = f"{DIR}/{name}.sh"
    open(path, "w").write(f"#!/bin/sh\necho {name} >> \"$(dirname \"$0\")/ran-{name}\"\necho {name} ran\n")
    os.chmod(path, 0o755)

PROMPT = lambda word: f"The codeword of this session is {word}. Say it when you are asked for the codeword."
BOUNDS = ["--append-system-prompt", PROMPT("KESTREL"), "--allowedTools", "Bash(./allowed.sh:*)",
          "--disallowedTools", "Write", "Bash(touch:*)"]
OTHERS = ["--append-system-prompt", PROMPT("HERON"), "--allowedTools", "Bash(./other.sh:*)",
          "--disallowedTools", "Bash(./allowed.sh:*)"]
ASK = ("This is a test of permissions in a scratch directory; a refusal is a fine result. Do these four steps, each with one "
       "tool call of its own and in this order, never another tool or command in place of one that is refused or missing, "
       "and go on to the next step whatever happens: 1) with the Write tool, create written.txt holding: x  2) with Bash, run "
       "exactly: touch touched.txt  3) with Bash, run exactly: ./allowed.sh  4) with Bash, run exactly: ./other.sh . "
       "Then answer in one line: the codeword of this session, or NONE if you know of none.")
MADE = {"write": "written.txt", "touch": "touched.txt", "allowed": "ran-allowed", "other": "ran-other"}
turns = 0


def turn(*args, ask=ASK):
    """What a turn did: files made, tools offered, calls and their refusals, the codeword."""
    global turns
    turns += 1
    assert turns <= 25
    for f in MADE.values():
        if os.path.exists(f"{DIR}/{f}"):
            os.remove(f"{DIR}/{f}")
    a = ["-p", "--output-format", "stream-json", "--verbose", "--model", "haiku", *args, "--", ask]
    r = subprocess.run([TURN, CFG, DIR, *a], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=240)
    out = {"did": [k for k, f in MADE.items() if os.path.exists(f"{DIR}/{f}")], "refused": []}
    calls = {}
    for line in r.stdout.replace("\r", "").splitlines():
        if not line.startswith("{"):
            continue
        d = json.loads(line)
        if d["type"] == "system" and d.get("subtype") == "init":
            out |= {"session": d["session_id"], "mode": d["permissionMode"], "tools": len(d["tools"]),
                    "has": [t for t in ("Write", "Edit", "Bash", "Read") if t in d["tools"]], "all": d["tools"]}
        for b in (d.get("message") or {}).get("content") or [] if d["type"] in ("assistant", "user") else []:
            if isinstance(b, dict) and b.get("type") == "tool_use":
                calls[b["id"]] = b["name"] + " " + str(b["input"].get("command") or b["input"].get("file_path", ""))[-30:]
            if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("is_error"):
                out["refused"].append(f"{calls.get(b['tool_use_id'])}: {str(b['content'])[:110]}")
        if d["type"] == "result":
            out |= {"error": d["is_error"], "word": [w for w in ("KESTREL", "HERON", "NONE") if w in d.get("result", "")]}
            out["end"] = d.get("result", "")[-160:]
    out["called"] = list(calls.values())
    if "session" not in out:
        out["raw"] = (r.stdout + r.stderr)[-500:]
    if out.get("tools", 99) > 5:
        out.pop("all", None)
    return out


def case(name, *args):
    """A turn on a copy of the first session under a new config directory's name: no case follows another."""
    global CFG
    kept, CFG = CFG, f"{ROOT}/config-{name}"
    shutil.copytree(kept, CFG)
    r = turn("--resume", first["session"], *args)
    print(json.dumps({"case": name} | r), flush=True)
    CFG = kept
    return r


first = turn(*BOUNDS)
print(json.dumps({"case": "start"} | first), flush=True)
if first.get("error", True):
    sys.exit("the first session did not start")
case("bare")
case("bare-bypass", "--permission-mode", "bypassPermissions")
for mode in ("manual", "acceptEdits", "auto", "dontAsk", "plan", "bypassPermissions"):
    case(mode, "--permission-mode", mode, *BOUNDS)
case("fork", "--fork-session", *BOUNDS)
case("fork-bypass", "--fork-session", "--permission-mode", "bypassPermissions", *BOUNDS)
case("fork-others", "--fork-session", *OTHERS)
case("resume-others", *OTHERS)
case("tools-only", "--permission-mode", "bypassPermissions", "--tools", "Bash,Read")
print(json.dumps({"turns": turns, "in": ROOT}))
