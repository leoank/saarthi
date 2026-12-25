#!/usr/bin/env python3
"""EXP-20261225-fbbhdp: the same steps with each agent. turns.py gemini|codex"""
import json, os, shutil, subprocess, sys, time

from acp import *
from agent import check, listening, note, port, result, start

who = sys.argv[1]
G = who == "gemini"
runs = lambda what: subprocess.run(["pgrep", "-f", what], capture_output=True).returncode == 0
of = lambda kind, **more: lambda v: v.get("method") == "session/update" and v["params"]["update"]["sessionUpdate"] == kind and all(v["params"]["update"].get(k) == x for k, x in more.items())


def shell(command):
    """The agent's own word for a shell command that it has to ask for."""
    if G:
        return "tool run_shell_command " + json.dumps({"command": command, "description": "a test"})
    return "tool exec_command " + json.dumps({"cmd": command, "sandbox_permissions": "require_escalated", "justification": "a test"})


def shape(v, deep=5):
    if isinstance(v, dict):
        return {k: shape(x, deep - 1) for k, x in v.items()} if deep else "{..}"
    if isinstance(v, list):
        return [shape(x, deep - 1) for x in v[:4]] if deep else "[..]"
    return v[:140] if isinstance(v, str) else v


# ---- P4, P1: the handshake
a = Acp(who, "hello-2")
r = a.hello(2, {"session": {}, "elicitation": {"form": {}}})
note("asked for version 2", {k: r.get("result", {}).get(k) for k in ("protocolVersion", "capabilities", "agentCapabilities")} if "result" in r else r)
v2 = r.get("result", {}).get("protocolVersion")
a.close()
a = Acp(who, "turns")
r = a.hello()["result"]
note("asked for version 1", shape({k: v for k, v in r.items() if k != "authMethods"}), "ways in", [m["id"] for m in r["authMethods"]])
check("P4 version 1", r["protocolVersion"] == 1, "and 2" if v2 == 2 else f"offered 2, it said {v2}")
can = r["agentCapabilities"]
r = a.new()
s = r.get("result", {})
note("a session's answer", shape({k: v for k, v in s.items() if k != "models"}, 4), "models", len((s.get("models") or {}).get("availableModels", [])))
check("P1 a session, under a name of its own", bool(a.session))

# ---- P6, P9, P10: a turn of text
at = len(a.seen)
w = a.prompt(("do: " if not G else "do: think why this | ") + "say one two three")
r = w(40)
e = a.seen[at:]
note("a turn", kinds(e), "its end", r.get("result") or r)
note("the pieces", shape([u for u in updates(e) if u["sessionUpdate"].endswith("_chunk")]))
note("the rest", shape([u for u in updates(e) if not u["sessionUpdate"].endswith("_chunk") and u["sessionUpdate"] != "available_commands_update"]))
time.sleep(1)
after = kinds(a.seen[at + len(e):])
check("P6 the turn's end is the prompt's answer, after its last update", said(e) == "one two three" and r["result"]["stopReason"] == "end_turn", "said after it", after)
check("P10 a piece names its message", (updates(e) and any("messageId" in u for u in updates(e) if u["sessionUpdate"] == "agent_message_chunk")) != G)

# ---- P7: leave and refusal
at = len(a.seen)
w = a.prompt("do: " + shell("touch ran; echo it ran") + " ;; echo")
g = a.request(at)
time.sleep(2)
held = g is not None and not os.path.exists(f"{WORK}/ran")
note("asked", shape(g))
pick = lambda g, *kinds: next((o["optionId"] for k in kinds for o in g["params"]["options"] if o["kind"] == k), None)
if g:
    a.answer(g, {"outcome": {"outcome": "selected", "optionId": pick(g, "allow_once")}})
r = w(40)
e = a.seen[at:]
note("allowed", kinds(e), shape([u for u in updates(e) if u["sessionUpdate"].startswith("tool_call")]))
check("P7 held until it is answered, then run", held and os.path.exists(f"{WORK}/ran"), said(e), r.get("error"))
at = len(a.seen)
w = a.prompt("do: " + shell("touch refused") + " ;; echo")
g = a.request(at)
if g:
    a.answer(g, {"outcome": {"outcome": "selected", "optionId": pick(g, "reject_once", "reject_always")}})
r = w(40)
e = a.seen[at:]
note("refused", kinds(e), "end", r.get("result") or r, "said", said(e), "the model was told", asked()[-1]["said"][-2:])
check("P7 refused, and it did not run", g and not os.path.exists(f"{WORK}/refused"))
note("a refusal", "ends the turn" if (r.get("result") or {}).get("stopReason") == "cancelled" or not said(e) else "is told to the model, which goes on")

if not G:
    at = len(a.seen)
    w = a.prompt('do: tool exec_command {"cmd": "echo within its sandbox"} ;; echo')
    g = a.request(at, secs=5)
    r = w(40)
    note("a command that asks for no more than the sandbox gives: asked for", bool(g), said(a.seen[at:]))

# ---- a file made and edited
open(f"{WORK}/b.txt", "w").write("one\ntwo\nthree\n")
at = len(a.seen)
if G:
    w = a.prompt('do: tool replace ' + json.dumps({"file_path": f"{WORK}/b.txt", "instruction": "two is 2", "old_string": "two", "new_string": "2"}) + " ;; echo")
else:
    w = a.prompt("do: tool apply_patch " + json.dumps({"raw": "*** Begin Patch\n*** Update File: b.txt\n@@\n one\n-two\n+2\n three\n*** End Patch\n"}) + " ;; echo")
g = a.request(at, secs=8)
if g:
    note("asked for an edit", shape(g))
    a.answer(g, {"outcome": {"outcome": "selected", "optionId": pick(g, "allow_once")}})
r = w(40)
e = a.seen[at:]
note("an edit", "asked for" if g else "not asked for", kinds(e), shape([u for u in updates(e) if u["sessionUpdate"].startswith("tool_call")], 6), open(f"{WORK}/b.txt").read().split())

# ---- P6, cancels
at = len(a.seen)
w = a.prompt("do: slow 30 a long story")
a.until(of("agent_message_chunk"), 20, at)
t = time.time()
a.tell("session/cancel", sessionId=a.session)
r = w(10)
time.sleep(0.5)
note("cancelled in the text", r.get("result") or r, f"{time.time() - t - 0.5:.2f}s", "the model was", asked()[-1]["answer"], "after it", kinds(a.seen[w.at:])[-3:])
check("P6 a cancel in the text ends it as cancelled", (r.get("result") or {}).get("stopReason") == "cancelled")
at = len(a.seen)
w = a.prompt("do: " + shell("touch refused; sleep 1") + " ;; echo")
g = a.request(at)
a.tell("session/cancel", sessionId=a.session)
early = w(4)
if g:
    a.answer(g, {"outcome": {"outcome": "cancelled"}})
r = w(10)
note("cancelled at an open question", "before the question is answered", early.get("result") or early, "after", r.get("result") or r)
check("P6 a cancel at an open question ends it as cancelled", (r.get("result") or {}).get("stopReason") == "cancelled" and not os.path.exists(f"{WORK}/refused"))
at = len(a.seen)
w = a.prompt("do: " + shell("sleep 35381 & sleep 35382") + " ;; echo")
g = a.request(at)
if g:
    a.answer(g, {"outcome": {"outcome": "selected", "optionId": pick(g, "allow_once")}})
for _ in range(100):
    if runs("^sleep 35382"):
        break
    time.sleep(0.1)
ran = runs("^sleep 35382")
a.tell("session/cancel", sessionId=a.session)
r = w(10)
time.sleep(1)
note("cancelled in a tool", r.get("result") or r, "ran", ran, "its processes after", (runs("^sleep 35381"), runs("^sleep 35382")))

# ---- P8: a second prompt while one runs
at = len(a.seen)
w = a.prompt("do: slow 4 the first one")
a.until(of("agent_message_chunk"), 20, at)
if can.get("_meta", {}) is not None and not G:
    r = a.ask("_session/steering", 10, sessionId=a.session, prompt=[{"type": "text", "text": "do: say steered"}])
    note("_session/steering", r.get("result") or r)
    r = w(20)
    note("a turn with a steer in it", kinds(a.seen[at:]), said(a.seen[at:]), r.get("result", r).get("stopReason") if "result" in r else r)
    at = len(a.seen)
    w = a.prompt("do: slow 3 the first one")
    a.until(of("agent_message_chunk"), 20, at)
w2 = a.prompt("do: say the second one")
r2, r1 = w2(20), w(20)
note("a second prompt in a turn: the second", r2.get("result") or r2, "the first", r1.get("result") or r1, said(a.seen[at:]))

# ---- modes, models, options
for method, more in (("session/set_mode", {"modeId": (s.get("modes") or {}).get("availableModes", [{}])[-1].get("id", "none")}),
                     ("session/set_model", {"modelId": "gemini-2.5-pro" if G else "gpt-6.2-sol[low]"}),
                     ("session/set_config_option", {"configId": "model", "value": "gpt-6.2-sol"})):
    at = len(a.seen)
    r = a.ask(method, 10, sessionId=a.session, **more)
    note(method, more, shape(r.get("result", r), 2), kinds(a.seen[at:]))
note("its options", [(o["id"], o.get("currentValue"), [x.get("value") for x in o.get("options", [])][:8]) for o in s.get("configOptions") or []])
w = a.prompt("do: say changed")
w(20)
note("the model after it", asked()[-1]["path"], asked()[-1]["model"], asked()[-1]["thinking"])
if G:  # the last mode is `plan`
    a.ask("session/set_mode", sessionId=a.session, modeId="default")

# ---- an error, and a rate limit
for what in ("fail 400 1", "fail 429 9"):
    at, k, t = len(a.seen), len(asked()), time.time()
    w = a.prompt(f"do: {what} | say never")
    r = w(45)
    note(what, "said", said(a.seen[at:])[:300], shape(r.get("result") or r.get("error") or r), "requests", len(asked()) - k, f"{time.time() - t:.0f}s", kinds(a.seen[at:]), shape([u for u in updates(a.seen[at:]) if u["sessionUpdate"] == "notice"]))
    if "error" in r and r["error"].get("message") == "no answer":
        a.tell("session/cancel", sessionId=a.session)
        w(10)

# ---- P11: the node's question tool
m, l = port(), f"{ROOT}/ask.log"
start("python3", os.path.join(os.path.dirname(os.path.abspath(sys.modules["agent"].__file__)), "ask.py"), str(m), "s3cret", "4", l)
listening(m)
first = a.session
r = a.new(mcpServers=[{"type": "http", "name": "saarthi", "url": f"http://127.0.0.1:{m}/mcp", "headers": [{"name": "Authorization", "value": "Bearer s3cret"}]}])
time.sleep(2)
at = len(a.seen)
w = a.prompt("do: say look")
w(20)
names = json.dumps(asked()[-1]["tools"])
tool = "mcp_saarthi_ask_user_question" if G else "mcp__saarthi::ask_user_question"
note("the tools with it", names)
at = len(a.seen)
w = a.prompt("do: tool " + tool + ' {"questions": [{"question": "Which tea?", "header": "Tea", "options": []}]} ;; echo')
g = a.request(at, secs=6)
if g:
    note("its own question about that tool", shape(g))
    a.answer(g, {"outcome": {"outcome": "selected", "optionId": pick(g, "allow_once")}})
r = w(40)
heard = [json.loads(x) for x in open(l)]
note("the question", kinds(a.seen[at:]), said(a.seen[at:]), [(x["method"], x.get("bearer")) for x in heard][-3:])
check("P11 the node's question tool is reached, with its bearer, and its answer is the call's result", "Sencha" in said(a.seen[at:]))

# ---- P3: the session in another process
for method in ("session/list",):
    note(method, shape(a.ask(method, 10, cwd=WORK), 5))
note("stdin closed: exit", a.close())
note("what it left on disk", subprocess.run("find . -type f -size +0 | grep -v -E 'node_modules|/tmp/|cache|\\.git/' | head -30", shell=True, cwd=os.environ.get("X", f"{ROOT}/home"), capture_output=True, text=True).stdout.split())
b = Acp(who, "again")
b.hello()
at = len(b.seen)
r = b.ask("session/load", 30, sessionId=first, cwd=WORK, mcpServers=[])
by = len(b.seen)
b.quiet()
e = b.seen[at:]
note("session/load", shape(r.get("result", r), 1), kinds(e)[:20], len(updates(e)), "updates, of them after its answer", len(updates(b.seen[by:])))
b.session = first
w = b.prompt("do: say gone on")
w(30)
check("P3 an earlier session is loaded in another process, and its history goes to the model", said(b.seen[w.at:]) == "gone on" and len(asked()[-1]["said"]) > 3, len(asked()[-1]["said"]))
note("the replay", shape([u for u in updates(e)][:3]))
if can.get("sessionCapabilities", {}).get("resume") is not None:
    b.close()
    b = Acp(who, "resumed")
    b.hello()
    at = len(b.seen)
    r = b.ask("session/resume", 30, sessionId=first, cwd=WORK, mcpServers=[])
    note("session/resume", "ok" if "result" in r else r, kinds(b.seen[at:]))
    r = b.ask("session/fork", 30, sessionId=first, cwd=WORK, mcpServers=[])
    note("session/fork", shape({k: v for k, v in (r.get("result") or r).items() if k == "sessionId" or k in ("code", "message")}))
    if "result" in r:
        b.session = r["result"]["sessionId"]
        w = b.prompt("do: say in the fork")
        w(20)
        note("in the fork", said(b.seen[w.at:]), len(asked()[-1]["said"]), "messages sent")
b.close()

if G:
    b = Acp(who, "untrusted", trusted=False)
    b.hello()
    r = b.new(mcpServers=[{"type": "http", "name": "saarthi", "url": f"http://127.0.0.1:{m}/mcp", "headers": [{"name": "Authorization", "value": "Bearer s3cret"}]}])
    b.quiet()
    w = b.prompt("do: say look")
    w(20)
    note("without GEMINI_CLI_TRUST_WORKSPACE: the question tool is there", "saarthi" in json.dumps(asked()[-1]["tools"]), [v["params"]["update"].get("content") for v in b.seen if v.get("method") == "session/update" and v["params"]["update"]["sessionUpdate"] == "notice"], open(b.err).read()[-300:])
    b.close()
else:
    b = Acp(who, "own-mode", mode=None)
    b.hello()
    b.new()
    w = b.prompt("do: " + shell("echo reviewed") + " ;; echo")
    g = b.request(w.at, secs=5)
    r = w(60)
    note("left in its own mode: the person was asked", bool(g), said(b.seen[w.at:])[:200], "by requests of a model", sorted({x["model"] for x in asked()[-6:]}))
    b.close()

# ---- a credential through the protocol: its `gateway`
os.remove(f"{HOME}/.gemini/settings.json" if G else f"{HOME}/.codex/config.toml")
cmd, env = AGENTS[who]()
os.remove(f"{HOME}/.gemini/settings.json" if G else f"{HOME}/.codex/config.toml")
AGENTS[who] = lambda **_: (cmd, {"NO_BROWSER": "1"})
c = Acp(who, "gateway")
r = c.hello(caps=CAPS | {"auth": {"_meta": {"gateway": True}}})
note("ways in", [(x["id"], x.get("_meta")) for x in r["result"]["authMethods"]])
base = f"http://127.0.0.1:{n}" + ("" if G else "/v1")
r = c.ask("authenticate", 20, methodId="gateway", _meta={"gateway": {"baseUrl": base, "headers": {"x-saarthi": "the-session", "authorization": "Bearer dummy"}, "providerName": "saarthi"}})
note("authenticate", r.get("result", r))
r = c.new()
w = c.prompt("do: say by the gateway")
r = w(30)
last = asked()[-1]
check("a base address and headers of ours by the protocol, with nothing in a file or the environment", said(c.seen[w.at:]) == "by the gateway" and "x-saarthi" in last["headers"], last["path"], last["credential"], r.get("error"))
c.close()
result(agent=who)
