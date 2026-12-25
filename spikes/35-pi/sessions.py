#!/usr/bin/env python3
"""EXP-20261225-eza01j, P6, P7 and P13: ids, what is in the file and when, resume, fork, a file cut by us, a kill; and what the
tools and a compaction look like there."""
import glob, hashlib, json, os, signal, subprocess, time, uuid

from agent import ROOT, WORK, check, model, note, result
from pi import AGENT, Pi, kinds, models, reply

n, log = model()
models(f"http://127.0.0.1:{n}")
of = lambda kind: lambda v: v.get("type") == kind
files = lambda: sorted(glob.glob(f"{AGENT}/sessions/*/*.jsonl"))
lines = lambda f: [json.loads(l) for l in open(f)]
runs = lambda what: subprocess.run(["pgrep", "-f", what], capture_output=True).returncode == 0
short = lambda e: e["type"] + (":" + e["message"]["role"] if e["type"] == "message" else "")

# ---- the id, and what the file has at a turn's end
me = str(uuid.uuid4())
p = Pi("first", "--session-id", me)
open(f"{WORK}/b.txt", "w").write("one\ntwo\nthree\n")
late, at_message = [], []
for text in ['do: think why | say hello', 'do: tool bash {"command": "echo out; echo err >&2; exit 3"} ;; echo', 'do: tool write {"path": "n.txt", "content": "new\\n"} ;; tool edit {"path": "b.txt", "edits": [{"oldText": "two", "newText": "2"}]} && tool read {"path": "b.txt"} ;; say edited']:
    at = len(p.seen)
    p.ask("prompt", message=text)
    p.until(lambda v: v.get("type") == "message_end" and v["message"]["role"] == "assistant", 20, at)
    p.until(of("agent_settled"), 20, at)
    f = lines(files()[0])
    late.append(f[-1].get("message", {}).get("content") == [v for v in p.seen if v["type"] == "message_end"][-1]["message"]["content"])
check("P6 the session has the id it was given", p.ask("get_state")["data"]["sessionId"] == me and me in files()[0], os.path.basename(files()[0]))
check("the file has the whole turn when agent_settled is read", all(late), late)
f = lines(files()[0])
note("the file", [short(e) for e in f])
ends = [v["message"] for v in p.seen if v["type"] == "message_end"]
kept = [e["message"] for e in f if e["type"] == "message"]
check("every message of the stream is a line of the file, the same", kept == ends, len(kept), len(ends))
note("a message in the stream has an id of its own", ["id" in v["message"] or "entryId" in v for v in p.seen if v["type"] == "message_end"][:3], "in the file", [e.get("id") for e in f][:4])
for e in f:
    if e["type"] == "message" and e["message"]["role"] == "toolResult":
        note("a result", {k: v for k, v in e["message"].items() if k != "timestamp"})
note("a call", [c for m in kept if m["role"] == "assistant" for c in m["content"] if c["type"] == "toolCall"][1])
note("thinking", [c for m in kept if m["role"] == "assistant" for c in m["content"] if c["type"] == "thinking"][:1])
note("tool_execution_end of the edit", [v for v in p.seen if v["type"] == "tool_execution_end" and v["toolName"] == "edit"])
note("the shell's environment", [k for k in ("PI_SESSION_ID", "PI_SESSION_FILE")])
p.turn("do: tool bash {\"command\": \"env | grep -E '^(PI_|AI_AGENT)' | cut -d= -f1 | sort | tr '\\\\n' ' '\"} ;; echo")
note(log()[-1]["said"][-1])
leaf = p.ask("get_entries")["data"]["leafId"]
check("the leaf is the file's last line", lines(files()[0])[-1]["id"] == leaf)
note("exit", p.close())

# ---- resume
before = log()[-1]
p = Pi("resumed", "--session-id", me)
st = p.ask("get_state")["data"]
e = p.turn("do: say still here")
check("P6 the same arguments go on with it, in another process, its history sent", len(files()) == 1 and st["messageCount"] > 0 and reply(e) == "still here" and any("edited" in t for _, t in log()[-1]["said"]),
      st["messageCount"], open(p.err).read()[:200])
note("said at the start of a resume, before any prompt", kinds(p.seen[:3]))
elsewhere = f"{ROOT}/other"
os.makedirs(elsewhere)
p.close()
q = Pi("resumed-elsewhere", "--session-id", me, cwd=elsewhere)
note("the same id from another directory", q.ask("get_state")["data"]["messageCount"], len(files()), "files", open(q.err).read()[:200])
q.close()
q = Pi("session-elsewhere", "--session", me, cwd=elsewhere)
s, _ = q.until(lambda v: True, 3)
note("--session from another directory", s, (q.ask("get_state", 4).get("data") or {}).get("messageCount"), open(q.err).read()[:300])
q.close()

# ---- fork
mine = [f for f in files() if me in f and "work" in f][0]
whole = hashlib.sha256(open(mine, "rb").read()).hexdigest()
child = str(uuid.uuid4())
p = Pi("fork", "--fork", mine, "--session-id", child)
st = p.ask("get_state")["data"]
note("a fork's state", {k: st[k] for k in ("sessionId", "messageCount", "sessionFile")})
e = p.turn("do: say in the child")
theirs = lines(st["sessionFile"])
own = {x.get("id") for x in lines(mine)[1:]}
note("the fork's head", theirs[0], [short(x) for x in theirs][:4])
check("P7 a fork: a file of its own that names its parent, its entries under their old ids, the parent as it was",
      st["sessionId"] == child and theirs[0].get("parentSession") == mine and own < {x.get("id") for x in theirs[1:]} and hashlib.sha256(open(mine, "rb").read()).hexdigest() == whole)
prompts = p.ask("get_fork_messages")["data"]["messages"]
r = p.ask("fork", entryId=prompts[1]["entryId"])
st = p.ask("get_state")["data"]
note("fork over RPC at the second prompt", r, st["messageCount"], os.path.basename(st["sessionFile"]))
at_answer = p.ask("fork", entryId=[x["id"] for x in theirs if x["type"] == "message" and x["message"]["role"] == "assistant"][0])
note("at an answer", at_answer.get("error"))
r = p.ask("switch_session", sessionPath=mine)
a = p.ask("clone")
st = p.ask("get_state")["data"]
note("clone", a["data"], st["sessionId"] not in (me, child), st["messageCount"])
p.close()

# ---- a file written by us, as a restore writes one: cut at an answer, another directory, another id
cut = lines(mine)
stop = [i for i, x in enumerate(cut) if x["type"] == "message" and x["message"]["role"] == "assistant"][2] + 1
third = str(uuid.uuid4())
head = cut[0] | {"id": third, "cwd": elsewhere}
slug = "--" + elsewhere.strip("/").replace("/", "-") + "--"
os.makedirs(f"{AGENT}/sessions/{slug}", exist_ok=True)
ours = f"{AGENT}/sessions/{slug}/2026-12-25T00-00-00-000Z_{third}.jsonl"
open(ours, "w").write("".join(json.dumps(x) + "\n" for x in [head, *cut[1:stop]]))
p = Pi("restored", "--session-id", third, cwd=elsewhere)
e = p.turn("do: say restored")
check("P7 a file cut by us at an answer, for another directory, is gone on with", reply(e) == "restored" and len(log()[-1]["said"]) > 2 and lines(ours)[stop]["parentId"] == cut[stop - 1]["id"], [short(x) for x in lines(ours)][-4:])
note("the system prompt after a move: its directory", [x["message"]["sections"].get("cwd") for x in lines(ours) if x["type"] == "message" and x["message"]["role"] == "system"])
p.close()
# Cut in the middle of a call: its result is not there.
open_call = [i for i, x in enumerate(cut) if x["type"] == "message" and x["message"]["role"] == "assistant" and any(c["type"] == "toolCall" for c in x["message"]["content"])][0] + 1
fourth = str(uuid.uuid4())
ours = f"{AGENT}/sessions/{slug}/2026-12-25T00-00-01-000Z_{fourth}.jsonl"
open(ours, "w").write("".join(json.dumps(x) + "\n" for x in [head | {"id": fourth}, *cut[1:open_call]]))
p = Pi("cut-in-a-call", "--session-id", fourth, cwd=elsewhere)
e = p.turn("do: say despite the open call")
note("cut in the middle of a call", reply(e), log()[-1]["said"][-3:])
p.close()

# ---- a compaction
p = Pi("compaction", "--session-id", me)
long = lambda: [p.turn("do: say " + "word " * 9000) for _ in range(3)]
long()
e = p.turn("do: big 990000 | say nearly full")
note("nearly full", kinds(e), [v for v in e if v["type"] == "compaction_start"])
check("P2 a compaction by itself comes after agent_end and before agent_settled", kinds(e)[-4:] == ["agent_end", "compaction_start", "compaction_end", "agent_settled"])
long()
at = len(p.seen)
r = p.ask("compact", 30)
note("compact", {k: (str(v)[:200]) for k, v in (r.get("data") or r).items()}, kinds(p.seen[at:]))
note("its line", {k: str(v)[:120] for k, v in lines(mine)[-1].items()})

# ---- P13: killed, and told to go
for how, sig in (("killed", signal.SIGKILL), ("terminated", signal.SIGTERM)):
    at = len(p.seen)
    p.ask("prompt", message='do: tool bash {"command": "sleep 35379 & sleep 35380"} ;; echo')
    p.until(of("tool_execution_start"), 10, at)
    time.sleep(0.7)
    inner = subprocess.run(["pgrep", "-g", str(p.p.pid)], capture_output=True, text=True).stdout.split()
    note("process group of Pi", len(inner), "of its tools", subprocess.run("ps -o pid,ppid,pgid,command -p $(pgrep -f '^sleep 353(79|80)' | paste -sd, -)", shell=True, capture_output=True, text=True).stdout.splitlines()[1:])
    os.kill(p.p.pid, sig)  # sandbox-exec has become Pi
    code = None
    try:
        code = p.p.wait(15)
    except subprocess.TimeoutExpired:
        pass
    time.sleep(1)
    alive = runs("^sleep 353(79|80)")
    note(f"{how}: exit {code}, its tools' processes", "live on" if alive else "gone", "last lines", [short(x) for x in lines(mine)][-3:])
    if sig == signal.SIGKILL:
        check("P13 killed, its tools' processes live on", alive)
    [os.kill(int(i), signal.SIGKILL) for i in subprocess.run(["pgrep", "-f", "^sleep 353(79|80)"], capture_output=True, text=True).stdout.split()]
    p = Pi(f"after-{how}", "--session-id", me)
    e = p.turn("do: say after that")
    note("gone on with", reply(e), log()[-1]["said"][-3:], kinds(e))
result()
