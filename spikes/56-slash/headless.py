#!/usr/bin/env python3
"""EXP-20261229-26appq: what a headless Claude Code does with a line that begins with a slash, started as the node starts it."""
import glob, json, os, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../35-pi"))
from agent import HOME, ROOT, WORK, Lines, confined, model, note

n, log = model()
CLAUDE = os.environ["CLAUDE"]
CONFIG = f"{HOME}/claude"
SID = "11111111-0000-4000-8000-%012d"


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)


put(f"{CONFIG}/.claude.json", json.dumps({"hasCompletedOnboarding": True, "projects": {WORK: {"hasTrustDialogAccepted": True}}}))
put(f"{CONFIG}/skills/mine/SKILL.md", "---\nname: mine\ndescription: Says mine\n---\ndo: say the skill mine was read\n")
put(f"{CONFIG}/commands/greet.md", "---\ndescription: Greets\n---\ndo: say greeted $1\n")
put(f"{WORK}/.claude/commands/project.md", "do: say of the project\n")
ENV = {"BROWSER": "/usr/bin/false", "CLAUDE_CONFIG_DIR": CONFIG, "CLAUDE_CODE_OAUTH_TOKEN": "a-token-that-is-none", "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{n}", "DISABLE_AUTOUPDATER": "1",
       "CLAUDE_CODE_TMPDIR": f"{ROOT}/tmp", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
count = 0


def begin(name, *more):
    global count
    count += 1
    sid = SID % count
    p = Lines(name, [CLAUDE, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--session-id", sid,
                     "--include-partial-messages", "--permission-mode", "auto", "--model", "claude-sonnet-5-6", *more], ENV)
    p.sid = sid
    return p


def records(p):
    f = glob.glob(f"{CONFIG}/projects/*/{p.sid}.jsonl")
    return [json.loads(l) for l in open(f[0])] if f else []


def kinds(seen):
    out = []
    for v in seen:
        k = v["type"] + (f":{v['subtype']}" if v.get("subtype") else "") + (f":{v['status']}" if v.get("subtype") == "status" else "")
        if v["type"] != "stream_event" and (not out or out[-1] != k):
            out.append(k)
    return out


def short(e):
    c = (e.get("message") or {}).get("content", e.get("content"))
    return [e["type"], e.get("subtype"), *[k for k in ("isMeta", "isCompactSummary", "isSynthetic") if e.get(k)], (json.dumps(c) if c is not None else "")[:330]]


def say(p, text):
    p.say({"type": "user", "message": {"role": "user", "content": text}})


def told(p, text, at, asked, had, secs):
    r, _ = p.until(lambda v: v.get("type") == "result", secs, at)
    time.sleep(1)
    print(f"\n== {text!r}")
    note("stream", kinds(p.seen[at:]))
    note("result", {k: r.get(k) for k in ("subtype", "is_error", "result", "num_turns")} if r else "NONE")
    note("the model was asked", [e["said"][-1] for e in log()[asked:] if e.get("said")] or "nothing")
    for e in records(p)[had:]:
        if e["type"] in ("user", "assistant", "system"):
            note("record", short(e))
    return r


def tries(p, text, secs=20):
    at, asked, had = len(p.seen), len(log()), len(records(p))
    say(p, text)
    return told(p, text, at, asked, had, secs)


def leaves(text):
    """Whether the session is the same one after it, and there at all."""
    p = begin("claude-leaves-" + text[1:].replace(" ", "-"))
    tries(p, "do: say one")
    at = len(p.seen)
    tries(p, text, 6)
    note("sessions named", sorted({v["session_id"][:8] + ":" + v["session_id"][-2:] for v in p.seen[at:] if v.get("session_id")}), "alive", p.p.poll() is None)
    if p.p.poll() is None:
        tries(p, "do: say two", 6)
    p.close()


if __name__ == "__main__" and sys.argv[1:]:
    for text in sys.argv[1:]:
        leaves(text)
elif __name__ == "__main__":
    p = begin("claude")
    tries(p, "do: say one")
    init = next(v for v in p.seen if v.get("subtype") == "init")
    note("init", {k: init.get(k) for k in ("slash_commands", "skills", "permissionMode")})
    for text in ["/compact", "/compact keep the numbers", "/model", "/model claude-opus-5-6", "/config", "/clear", "/context", "/help", "/status", "/mine", "/greet Ada", "/project",
                 "/nosuchthing", "/nosuchthing and more", "/etc/hosts is wrong", "/tmp is full", " /compact"]:
        tries(p, text)
    tries(p, "do: say after it")
    p.close()

    p = begin("claude-empty")
    tries(p, "/compact")
    p.close()

    print("\n=== at work")
    for text in ["/compact", "/mine", "/model", "/nosuchthing"]:
        p = begin(f"claude-at-work-{text[1:]}")
        tries(p, "do: say one")
        at, asked, had = len(p.seen), len(log()), len(records(p))
        say(p, "do: slow 5 a long answer")
        p.until(lambda v: v.get("type") == "stream_event", 10, at)
        time.sleep(1)
        say(p, text)
        first, to = p.until(lambda v: v.get("type") == "result", 20, at)
        second, _ = p.until(lambda v: v.get("type") == "result", 12, to)
        note("results", [r and r.get("result") for r in (first, second)])
        told(p, f"{text} at work", at, asked, had, 1)
        p.close()
