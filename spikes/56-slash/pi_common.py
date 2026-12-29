"""What the two scripts for Pi share."""
import json, os, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../35-pi"))
from agent import HOME, ROOT, WORK, model, note, result, check
from pi import AGENT, Pi, kinds, models

n, log = model()
models(f"http://127.0.0.1:{n}")


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)


SKILL = "---\nname: {0}\ndescription: Says {0}\n---\ndo: say the skill {0} was read\n"
put(f"{AGENT}/skills/mine/SKILL.md", SKILL.format("mine"))
put(f"{AGENT}/prompts/greet.md", "---\ndescription: Greets\n---\ndo: say greeted $1\n")
put(f"{WORK}/.pi/skills/theirs/SKILL.md", SKILL.format("theirs"))
put(f"{WORK}/.pi/prompts/project.md", "do: say of the project\n")

count = 0


def begin(name):
    global count
    count += 1
    f = f"{ROOT}/{name}.session.jsonl"
    put(f, json.dumps({"type": "session", "version": 3, "id": f"00000000-0000-4000-8000-{count:012}", "timestamp": "2026-12-29T00:00:00.000Z", "cwd": WORK}) + "\n")
    p = Pi(name, "--session", f, "--no-extensions", "--extension", "builtin:mcp", "--no-approve")
    p.file = f
    return p


def records(p):
    return [json.loads(l) for l in open(p.file)][1:]


def tries(p, text, secs=6, kind="prompt", **more):
    at, asked, had = len(p.seen), len(log()), len(records(p))
    r = p.ask(kind, **({"message": text, "streamingBehavior": "steer"} if kind == "prompt" else {}), **more)
    settled, _ = p.until(lambda v: v.get("type") == "agent_settled", secs, at)
    said = [e["said"][-1] for e in log()[asked:] if e.get("said")]
    state = p.ask("get_state")["data"]
    print(f"\n== {kind} {text!r} {more or ''}")
    note("answer", {k: r.get(k) for k in ("success", "error", "data")})
    note("events", kinds(p.seen[at:]))
    note("the model was asked", said or "nothing")
    note("records", [(e["type"], (e.get("message") or {}).get("role"), json.dumps(e)[:260] if e["type"] != "message" else "") for e in records(p)[had:]])
    note("settled", bool(settled), {k: state[k] for k in ("isStreaming", "isCompacting", "messageCount", "pendingMessageCount")})
    return r


