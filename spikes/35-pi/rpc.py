#!/usr/bin/env python3
"""EXP-20261225-eza01j, P1 to P5, P8 and P11: one Pi, turn by turn."""
import json, os, re, subprocess, time

from agent import HERE, ROOT, WORK, check, model, note, result
from pi import AGENT, DOCS, Pi, kinds, models, reply, results

n, log = model()
models(f"http://127.0.0.1:{n}")
# Tries again at once, and not after two seconds, four and eight.
json.dump({"retry": {"baseDelayMs": 200}}, open(f"{AGENT}/settings.json", "w"))
of = lambda kind: lambda v: v.get("type") == kind
count = lambda events, kind: sum(v["type"] == kind for v in events)
last = lambda: log()[-1]
runs = lambda what: subprocess.run(["pgrep", "-f", what], capture_output=True).returncode == 0

# ---- P1: every command there is, in an order in which each has something to answer.
p = Pi("commands")
said = {}
for kind, more in [("get_state", {}), ("get_messages", {}), ("get_available_models", {}), ("get_commands", {}), ("get_available_thinking_levels", {}),
                   ("set_session_name", {"name": "a name"}), ("set_steering_mode", {"mode": "all"}), ("set_follow_up_mode", {"mode": "all"}),
                   ("set_auto_compaction", {"enabled": False}), ("set_auto_retry", {"enabled": True}), ("abort_retry", {})]:
    said[kind] = p.ask(kind, **more)
turn = p.turn("do: think let me see | say one ;; say more")
note("a turn of text", kinds(turn))
second = p.turn("do: say two")
for kind, more in [("bash", {"command": "echo from the person"}), ("abort_bash", {}), ("get_session_stats", {}), ("get_last_assistant_text", {}), ("get_entries", {}), ("get_tree", {}),
                   ("get_fork_messages", {}), ("export_html", {"outputPath": f"{ROOT}/x.html"}), ("cycle_thinking_level", {}), ("set_thinking_level", {"level": "high"}),
                   ("set_model", {"provider": "anthropic", "modelId": "claude-opus-5"}), ("cycle_model", {}), ("compact", {}), ("clear_queue", {}), ("steer", {"message": "do: say idle steer"}),
                   ("follow_up", {"message": "do: say idle follow"}), ("clone", {}), ("abort", {}), ("new_session", {})]:
    said[kind] = p.ask(kind, **more)
said["fork"] = p.ask("fork", entryId="nothing")
said["switch_session"] = p.ask("switch_session", sessionPath=said["get_session_stats"]["data"]["sessionFile"])
said["nonsense"] = p.ask("nonsense")
at = len(p.seen)
p.p.stdin.write(b"not json\n"), p.p.stdin.flush()
broken, _ = p.until(lambda v: v.get("command") == "parse", 5, at)
documented = set(re.findall(r"(?m)^### ([a-z_]+)$", open(DOCS + "/rpc-commands.md").read()))
ok = {k: v["success"] for k, v in said.items()}
note("what each command came to", {k: (True if v["success"] else v.get("error")) for k, v in said.items()})
check("P1 every documented command answers with its id", documented <= {*ok, "prompt"} and None not in ok.values(), sorted(documented - {*ok, "prompt"}))
check("P1 a line that is no JSON is answered and the session goes on", broken and p.ask("get_state")["success"], broken)
note("get_state", {k: v for k, v in said["get_state"]["data"].items() if k != "model"})
note("get_session_stats", said["get_session_stats"].get("data"))
note("thinking levels", said["get_available_thinking_levels"]["data"], "models", len(said["get_available_models"]["data"]["models"]))
note("compact", said["compact"].get("data") or said["compact"].get("error"))
note("steer when idle", said["steer"], "follow_up when idle", said["follow_up"])
note("stdin closed: exit", p.close())

# ---- P2: a turn's end.
p = Pi("ends")
e = p.turn("do: fail 529 2 | say after two failures")
note("tried again", kinds(e))
note("auto_retry", [v for v in e if v["type"].startswith("auto_retry")], "entry", [v["entry"] for v in e if v["type"] == "entry_appended"][:1])
check("P2 a failure tried again: several agent_end, one agent_settled, the last thing said", count(e, "agent_end") == 3 and count(e, "agent_settled") == 1 and reply(e) == "after two failures",
      [v["willRetry"] for v in e if v["type"] == "agent_end"])
at = len(p.seen)
p.ask("prompt", message="do: slow 1.5 the first")
q = p.ask("follow_up", message="do: say the queued one")
_, to = p.until(of("agent_settled"), 20, at)
e = p.seen[at:to]
time.sleep(0.5)
note("a message queued", kinds(e), "answer", q.get("data"))
check("P2 a message queued: one agent_settled after both", count(e, "agent_settled") == 1 and reply(e) == "the queued one" and count(p.seen[to:], "message_end") == 0, count(e, "agent_end"))
e = p.turn("do: fail 429 9 | say never", 60)
end = [v for v in e if v["type"] == "message_end"][-1]["message"]
note("given up", kinds(e)[-6:], {k: end.get(k) for k in ("stopReason", "errorMessage", "content", "usage")}, [v for v in e if v["type"] == "auto_retry_end"], e[-1])
check("P8 a rate limit is an error in the end, and nothing says when it ends", end["stopReason"] == "error" and "429" in end["errorMessage"] and "reset" not in json.dumps(e), end.get("errorMessage"))
e = p.turn("do: fail 400 1 | say after a refusal")
note("a refused request", kinds(e), [v["message"].get("errorMessage") for v in e if v["type"] == "message_end"])
e = p.turn("do: say well again")
check("P2 the session goes on after an error", reply(e) == "well again")
json.dump({"at": 0}, open(f"{WORK}/a.json", "w"))

# ---- P3: the gate.
p.close()
p = Pi("gate", "--extension", f"{ROOT}/gate.ts") if os.system(f"cp {HERE}/gate.ts {ROOT}/gate.ts") == 0 else None
at = len(p.seen)
p.ask("prompt", message='do: tool bash {"command": "touch ran; echo it ran"} ;; echo')
g, to = p.until(of("extension_ui_request"), 20, at)
time.sleep(3)
held = not os.path.exists(f"{WORK}/ran") and count(p.seen[at:], "tool_execution_end") == 0
note("the question", g)
note("before it", kinds(p.seen[at:to]))
st = p.ask("get_state")["data"]
p.say({"type": "extension_ui_response", "id": g["id"], "confirmed": True})
p.until(of("agent_settled"), 20, at)
check("P3 held until the answer, then run", held and os.path.exists(f"{WORK}/ran"), {k: st[k] for k in ("isStreaming", "pendingMessageCount")}, reply(p.seen[at:]))
at = len(p.seen)
p.ask("prompt", message='do: tool bash {"command": "touch refused"} && tool read {"path": "a.json"} ;; echo')
g, to = p.until(of("extension_ui_request"), 20, at)
time.sleep(0.5)
both = count(p.seen[at:], "extension_ui_request")
p.say({"type": "extension_ui_response", "id": g["id"], "confirmed": False})
g2, _ = p.until(of("extension_ui_request"), 20, to)
p.say({"type": "extension_ui_response", "id": g2["id"], "confirmed": True})
p.until(of("agent_settled"), 20, at)
e = p.seen[at:]
note("a refusal and a leave", [(v["toolName"], v["isError"], v["result"]) for v in e if v["type"] == "tool_execution_end"])
check("P3 the refusal is the call's result, and reaches the model", not os.path.exists(f"{WORK}/refused") and last()["said"][-2] == ["tool", "error: The user said no."], last()["said"][-2:])
note("two calls in one answer: asked at a time", both)
p.close()
p = Pi("gate-says-why", "--extension", f"{ROOT}/gate.ts", env={"GATE": "input"})
at = len(p.seen)
p.ask("prompt", message='do: tool bash {"command": "touch refused"} ;; echo')
g, _ = p.until(of("extension_ui_request"), 20, at)
p.say({"type": "extension_ui_response", "id": g["id"], "value": json.dumps({"refused": "Not in this directory: use tmp."})})
p.until(of("agent_settled"), 20, at)
check("P3 with an input for a dialog a refusal says the person's own words", last()["said"][-1] == ["tool", "error: Not in this directory: use tmp."], last()["said"][-1])

# ---- P5, a gate open at the abort.
for name, env in (("with the turn's signal", "confirm"), ("without it", "deaf")):
    p.close()
    p = Pi("abort-gate-" + env, "--extension", f"{ROOT}/gate.ts", env={"GATE": env})
    at = len(p.seen)
    p.ask("prompt", message='do: tool bash {"command": "touch refused"} ;; echo')
    p.until(of("extension_ui_request"), 20, at)
    t = time.time()
    r = p.ask("abort", 5)
    s, _ = p.until(of("agent_settled"), 3, at)
    note(f"abort at an open gate, {name}", r, s, f"{time.time() - t:.1f}s", kinds(p.seen[at:])[-7:])
    ended = r["success"] is True and s is not None
    check(f"P5 at an open gate, {name}, the turn " + ("ends" if env == "confirm" else "hangs"), ended == (env == "confirm") and not os.path.exists(f"{WORK}/refused"))

# ---- P4: steering.
p.close()
p = Pi("steer")
at = len(p.seen)
p.ask("prompt", message='do: tool bash {"command": "sleep 1.5; echo slept"} ;; say the old way')
p.until(of("tool_execution_start"), 10, at)
none = p.ask("prompt", message="do: say with no behaviour")
r = p.ask("steer", message="do: say the new way")
_, to = p.until(of("agent_settled"), 20, at)
e = p.seen[at:to]
note("a prompt while it works", none.get("error"), "a steer", r["data"])
note("steered", kinds(e), [v for v in e if v["type"] == "queue_update"])
check("P4 a steer comes after the call and before the next request, in one turn", reply(e) == "the new way" and count(e, "agent_settled") == 1 and count(e, "agent_end") == 1 and last()["said"][-2][0] == "tool", last()["said"][-3:])
at = len(p.seen)
p.ask("prompt", message="do: slow 1.5 all of this is said")
r = p.ask("prompt", message="do: say then this", streamingBehavior="steer")
_, to = p.until(of("agent_settled"), 20, at)
e = p.seen[at:to]
note("steered while text streams", kinds(e), r["data"], [v["message"]["content"][0]["text"][:40] for v in e if v["type"] == "message_end"])

# ---- P5: aborts.
at = len(p.seen)
p.ask("prompt", message="do: slow 30 a long story")
p.until(lambda v: v.get("type") == "message_update" and v["assistantMessageEvent"]["type"] == "text_delta", 10, at)
t = time.time()
r = p.ask("abort")
s, _ = p.until(of("agent_settled"), 5, at)
m = [v["message"] for v in p.seen[at:] if v["type"] == "message_end"][-1]
note("abort in text", kinds(p.seen[at:]), {k: m.get(k) for k in ("role", "stopReason", "errorMessage", "content")}, f"{time.time() - t:.2f}s")
check("P5 in text", r["success"] and s == {"type": "agent_settled", "aborted": True} and m["stopReason"] == "aborted", s)
at = len(p.seen)
p.ask("prompt", message='do: tool bash {"command": "echo begun; sleep 35377 & sleep 35378"} ;; echo')
p.until(of("tool_execution_update"), 10, at)
time.sleep(0.5)
ran = runs("^sleep 35377"), runs("^sleep 35378")
r = p.ask("abort")
s, _ = p.until(of("agent_settled"), 5, at)
time.sleep(0.5)
note("abort in a tool", kinds(p.seen[at:]), results(p.seen[at:]), "ran", ran, "after", (runs("^sleep 35377"), runs("^sleep 35378")))
check("P5 in a tool, its processes gone", s and s["aborted"] and all(ran) and not runs("^sleep 3537[78]"))
at = len(p.seen)
p.ask("prompt", message="do: slow 20 a story")
p.ask("follow_up", message="do: say the queued one lives on")
r = p.ask("abort")
s, to = p.until(of("agent_settled"), 5, at)
time.sleep(1)
note("abort with one queued", kinds(p.seen[at:]), s, p.ask("get_state")["data"]["pendingMessageCount"])
left = p.turn("do: say what is next")
note("the next prompt, with that one still queued", [v["message"]["content"][0]["text"] for v in left if v["type"] == "message_end"])
check("abort leaves what is queued, for the turn after", reply(left) == "the queued one lives on")
r = p.ask("abort")
note("abort when idle", r)
e = p.turn("do: say begun", streamingBehavior="steer")
check("P4 a prompt that says steer begins a turn when nothing runs", reply(e) == "begun", e[0].get("data"))
r = p.ask("steer", message="do: say lost")
time.sleep(1)
check("a steer when nothing runs is taken, and waits for the next prompt", r["success"] and p.ask("get_state")["data"]["pendingMessageCount"] == 1 and not p.ask("get_state")["data"]["isStreaming"])
note("what was cleared", p.ask("clear_queue")["data"])

# ---- P11: the model and the thinking level in the middle.
at = len(p.seen)
p.ask("prompt", message='do: tool bash {"command": "sleep 1"} ;; say changed')
p.until(of("tool_execution_start"), 10, at)
before = last()
a, b = p.ask("set_model", provider="anthropic", modelId="claude-opus-5"), p.ask("set_thinking_level", level="high")
p.until(of("agent_settled"), 20, at)
note("a switch", [k for k in kinds(p.seen[at:]) if "changed" in k or "model" in k], before["model"], before["thinking"], "then", last()["model"], last()["thinking"])
check("P11 from the next request on", a["success"] and b["success"] and before["model"] == "claude-sonnet-5" and last()["model"] == "claude-opus-5")
at = len(p.seen)
other = p.ask("set_model", provider="openai", modelId="gpt-5.6")
e = p.turn("do: say from the other provider")
note("another provider's model", other.get("error") or other["data"]["provider"], reply(e), last()["path"])

# ---- P8: the sums.
stats = p.ask("get_session_stats")["data"]
used = [v["message"]["usage"] for v in p.seen if v["type"] == "message_end" and v["message"]["role"] == "assistant"]
sums = {k: sum(u[k] for u in used) for k in ("input", "output", "cacheRead", "cacheWrite")}
note("one message's usage", used[0], "stats", stats)
answered = [r for r in log() if r["answer"] == 200]
check("P8 the stats add up to the messages'", all(stats["tokens"][k] == sums[k] for k in sums), stats["tokens"], sums)
note("one assistant message", {k: v for k, v in [v["message"] for v in p.seen if v["type"] == "message_end" and v["message"]["role"] == "assistant"][0].items() if k != "content"})
note("stdin closed: exit", p.close(), open(p.err).read()[:300])
result()
