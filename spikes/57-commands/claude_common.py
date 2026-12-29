"""What the two scripts for Claude Code share."""
import glob, json, os, shutil, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, f"{HERE}/../35-pi")
from agent import HOME, ROOT, WORK, Lines, confined, model, note

n, log = model()
CLAUDE = os.environ["CLAUDE"]
CONFIG = f"{HOME}/claude"
shutil.copy(f"{HERE}/mcp.py", f"{ROOT}/mcp.py")
PYTHON = "/usr/bin/python3"


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)


put(f"{CONFIG}/.claude.json", json.dumps({"hasCompletedOnboarding": True, "projects": {WORK: {"hasTrustDialogAccepted": True}}}))
put(f"{CONFIG}/skills/mine/SKILL.md", "---\nname: mine\ndescription: Says mine\nargument-hint: <what>\n---\ndo: say the skill mine was read\n")
put(f"{CONFIG}/skills/hidden/SKILL.md", "---\nname: hidden\ndescription: For the model alone\nuser-invocable: false\n---\nx\n")
put(f"{CONFIG}/commands/greet.md", "---\ndescription: Greets\nargument-hint: [name] [how]\n---\ndo: say greeted $1\n")
put(f"{WORK}/.claude/commands/project.md", "do: say of the project\nand a second line\n")
put(f"{WORK}/.claude/commands/deep/er.md", "---\ndescription: |\n  Two lines\n  of it\n---\ndo: say deeper\n")
put(f"{WORK}/.claude/skills/theirs/SKILL.md", "---\nname: theirs\ndescription: \"Says \\e[31mtheirs\\x07 \\u202e\"\n---\nx\n")
HOOK = {"hooks": [{"type": "command", "command": f"cat >> {ROOT}/hooks.jsonl; echo >> {ROOT}/hooks.jsonl"}]}
SETTINGS = json.dumps({"hooks": {k: [HOOK] for k in ("SessionStart", "UserPromptSubmit", "Stop")}})
ENV = {"BROWSER": "/usr/bin/false", "CLAUDE_CONFIG_DIR": CONFIG, "CLAUDE_CODE_OAUTH_TOKEN": "a-token-that-is-none", "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{n}", "DISABLE_AUTOUPDATER": "1",
       "CLAUDE_CODE_TMPDIR": f"{ROOT}/tmp", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
count = 0


def begin(name, late=None, *more):
    global count
    count += 1
    sid = f"11111111-0000-4000-8000-{count:012}"
    if late is not None:
        put(f"{ROOT}/{name}.mcp.json", json.dumps({"mcpServers": {"notes": {"type": "stdio", "command": PYTHON, "args": [f"{ROOT}/mcp.py", str(late)]}}}))
        more = [*more, "--mcp-config", f"{ROOT}/{name}.mcp.json"]
    p = Lines(name, [CLAUDE, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--session-id", sid, "--include-partial-messages",
                     "--settings", SETTINGS, "--permission-mode", "auto", "--model", "claude-sonnet-5-6", *more], ENV)
    p.sid, p.n = sid, 0
    return p


def asks(p, subtype="initialize", secs=10, **more):
    p.n += 1
    me, at, t = f"q{p.n}", len(p.seen), time.time()
    p.say({"type": "control_request", "request_id": me, "request": {"subtype": subtype, **more}})
    r, _ = p.until(lambda v: v.get("type") == "control_response" and v["response"].get("request_id") == me, secs, at)
    return (r["response"] if r else {"subtype": "NO ANSWER"}), round(time.time() - t, 2)


def says(p, text, secs=20):
    at = len(p.seen)
    p.say({"type": "user", "message": {"role": "user", "content": text}})
    return p.until(lambda v: v.get("type") == "result", secs, at)[0]


def names(r):
    return [c["name"] for c in (r.get("response") or {}).get("commands") or []]


def brief(what, got):
    r, took = got
    note(what, r["subtype"], r.get("error") or "", f"{took} s", f"{len(names(r))} commands", f"{len(json.dumps(r))} bytes")
    return r


def kinds(seen):
    out = []
    for v in seen:
        k = v["type"] + (f":{v['subtype']}" if v.get("subtype") else "")
        if v["type"] != "stream_event" and (not out or out[-1] != k):
            out.append(k)
    return out


def records(p):
    f = glob.glob(f"{CONFIG}/projects/*/{p.sid}.jsonl")
    return [[e["type"], e.get("subtype")] for e in map(json.loads, open(f[0]))] if f else []


def hooks(p):
    all = [json.loads(l) for l in open(f"{ROOT}/hooks.jsonl") if l.strip()] if os.path.exists(f"{ROOT}/hooks.jsonl") else []
    return [(h["hook_event_name"], h.get("permission_mode")) for h in all if h["session_id"] == p.sid]


def init(p):
    return [v for v in p.seen if v.get("subtype") == "init"]


