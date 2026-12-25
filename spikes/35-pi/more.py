#!/usr/bin/env python3
"""EXP-20261225-eza01j, P10 and P12: the node's question tool over MCP, a call made from within a call, and the example of
subagents."""
import json, os, shutil, time

from agent import HERE, ROOT, WORK, check, listening, model, note, port, result, start
from pi import AGENT, DOCS, Pi, kinds, models, reply, results

n, log = model()
models(f"http://127.0.0.1:{n}")
for f in ("ask.ts", "gate.ts"):
    shutil.copy(f"{HERE}/{f}", ROOT)
of = lambda kind: lambda v: v.get("type") == kind
question = 'do: tool mcp__saarthi__ask_user_question {"questions": [{"question": "Which tea?", "header": "Tea", "options": []}]} ;; echo'


def ask(takes, timeout, name):
    n, l = port(), f"{ROOT}/{name}.log"
    start("python3", f"{HERE}/ask.py", str(n), "s3cret", str(takes), l)
    listening(n)
    p = Pi(name, "--extension", f"{ROOT}/ask.ts", env={"ASK_URL": f"http://127.0.0.1:{n}/mcp", "ASK_BEARER": "s3cret", "ASK_TIMEOUT": str(timeout)})
    return p, lambda: [json.loads(x) for x in open(l)]


p, told = ask(5, 86400, "question")
e = p.turn(question)
note("the call", kinds(e), results(e))
note("what the server heard", [(x["method"], x.get("bearer")) for x in told()])
check("P12 the question is asked with the session's bearer, held, and its answer is the call's result", "Sencha" in (reply(e) or ""), log()[-1]["said"][-1])
note("the tools the model is given", log()[-1]["tools"])
e = p.turn('do: tool bash {"command": "env | grep -c ASK_BEARER"} ;; echo')
note("the bearer in the shell's environment", results(e))
at = len(p.seen)
p.ask("prompt", message=question)
p.until(of("tool_execution_start"), 10, at)
time.sleep(1)
t = time.time()
r = p.ask("abort")
time.sleep(1.5)
note("an abort while it is asked", r["success"], f"{time.time() - t - 1.5:.1f}s", [x["method"] for x in told()][-2:])
check("P12 an abort takes the question back", told()[-1]["method"] == "hung up" or "cancelled" in told()[-1]["method"])
p.close()
p, told = ask(6, 2, "question-short")
e = p.turn(question)
note("a timeout of two seconds, an answer after six, keepalives in between", results(e))
p.close()

# ---- a call within a call
p = Pi("codemode", "--tools", "+codemode", "--extension", f"{ROOT}/gate.ts")
at = len(p.seen)
p.ask("prompt", message='do: tool codemode {"code": "const r = await tools.bash({command: \\"echo inner\\"}); return r;"} ;; echo')
asked = []
to = at
while True:
    v, to = p.until(lambda v: v.get("type") in ("extension_ui_request", "agent_settled"), 20, to)
    if not v or v["type"] == "agent_settled":
        break
    asked.append(json.loads(v["message"]))
    p.say({"type": "extension_ui_response", "id": v["id"], "confirmed": True})
note("codemode: asked for", asked)
note("its events", [{k: str(v.get(k))[:90] for k in ("type", "toolCallId", "toolName", "parentToolCallId")} for v in p.seen[at:] if v["type"] in ("tool_execution_start", "tool_execution_end")])
f = p.ask("get_state")["data"]["sessionFile"]
note("in the file", [(json.loads(l).get("message") or {}).get("toolName") or (json.loads(l).get("message") or {}).get("role") or json.loads(l)["type"] for l in open(f)][3:])
check("a call within a call is gated like any other", len(asked) == 2 and asked[1]["tool"] == "bash", results(p.seen[at:])[-1:])
p.close()

# ---- a gate that does not come up, and one whose holder goes
broken = {"missing": None, "syntax": "export default function (pi) {", "throws": "export default function () { throw new Error('no'); }"}
for name, body in broken.items():
    f = f"{ROOT}/{name}.ts"
    if body:
        open(f, "w").write(body)
    p = Pi(f"gate-{name}", "--extension", f)
    at = len(p.seen)
    st = p.ask("get_state", 5)
    ran = results(p.turn('do: tool bash {"command": "echo ran ungated"} ;; echo', 5)) if st["success"] else None
    note(f"a gate that is {name}", "exit", p.p.poll(), "a tool", ran, open(p.err).read()[:300])
    p.close()
    check(f"a gate that is {name}: no tool runs", not ran)
p = Pi("gate-left", "--extension", f"{ROOT}/gate.ts")
at = len(p.seen)
p.ask("prompt", message='do: tool bash {"command": "touch left"} ;; echo')
p.until(of("extension_ui_request"), 10, at)
f = p.ask("get_state")["data"]["sessionFile"]
code = p.close()
time.sleep(0.3)
check("stdin closed at an open gate: it ends and the tool does not run", not os.path.exists(f"{WORK}/left"), code, [(json.loads(l).get("message") or {}).get("role") for l in open(f)][-3:])

# ---- the example of subagents
example = f"{os.path.dirname(DOCS)}/examples/extensions/subagent"
shutil.copytree(example, f"{AGENT}/extensions/subagent", copy_function=shutil.copyfile)
os.system(f"chmod -R u+w {AGENT}/extensions")  # the store's directories are read-only
os.makedirs(f"{AGENT}/agents", exist_ok=True)
open(f"{AGENT}/agents/scout.md", "w").write("---\nname: scout\ndescription: looks\ntools: read, bash\n---\n\nYou look.\n")
p = Pi("subagent")
at = len(p.seen)
p.ask("prompt", message='do: tool subagent {"agent": "scout", "task": "do: tool bash {\\"command\\": \\"echo found; sleep 1\\"}"} ;; say all done')
p.until(of("agent_settled"), 40, at)
e = p.seen[at:]
note("the parent's events", kinds(e))
last = [v for v in e if v["type"] == "tool_execution_end"]
note("the call's result", {k: (str(v)[:300]) for k, v in (last[0]["result"] if last else {}).items()})
note("the keys of its details", {k: str(v)[:80] for k, v in (((last[0]["result"].get("details") or {}).get("results") or [{}])[0]).items()} if last else None)
note("requests", [(x["said"][0][0], x["said"][-1][1][:60], x["model"], x["tools"]) for x in log()[-4:]])
check("P10 a subagent is one call of the parent's", [v["toolName"] for v in e if v["type"] == "tool_execution_start"] == ["subagent"] and not last[0]["isError"], results(e))
note("its usage is in the parent's stats", p.ask("get_session_stats")["data"]["tokens"], "of the requests", [x["usage"] for x in log()[-4:]])
p.close()
result()
