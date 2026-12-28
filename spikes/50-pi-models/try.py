#!/usr/bin/env python3
"""EXP-20261228-23xen5: what the real Pi says of its models, and what asking costs."""
import json, os, shutil, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [f"{HERE}/../35-pi", f"{HERE}/../45-providers"]
import agent
from agent import ROOT, HOME, check, note, result
from pi import AGENT, Pi

way = "".join(f'(literal "{ROOT[:i]}")' for i, c in enumerate(ROOT) if c == "/" and i)
open(f"{ROOT}/confine.sb", "w").write(open(f"{HERE}/../35-pi/confine.sb").read() + f"(allow file-read-metadata {way})\n")
agent.HERE = ROOT
shutil.copy(f"{HERE}/../45-providers/guard.js", ROOT)
GUARD, KEY = f"{ROOT}/guard.log", "a-made-up-key-0123"
open(GUARD, "w").close()
LEVELS = ["off", "minimal", "low", "medium", "high", "xhigh", "max"]
n = 0


class Asked(Pi):
    """Pi with no model named, which its class always does."""

    def __init__(self, *more):
        global n
        n += 1
        super(Pi, self).__init__(f"{n:02}", [f"{sys.modules['pi'].PI}/bin/pi", "--mode", "rpc", *more], {"PI_OFFLINE": "1", "GUARD_LOG": GUARD})


def asks(*more):
    t = time.time()
    p = Asked("--no-session", "--no-extensions", "--extension", f"{ROOT}/guard.js", "--no-approve", "--no-tools", *more)
    models, state = p.ask("get_available_models"), p.ask("get_state")
    took = time.time() - t
    said = json.dumps(p.seen)
    levels = (p.ask("get_available_thinking_levels").get("data") or {}).get("levels")
    p.close()
    return (models.get("data") or {}).get("models"), (state.get("data") or {}).get("model"), took, said, levels


def works_out(m):
    """The levels by what is said of a model: a level is there unless its map has null for it, and the two highest only where the map has them."""
    if not m.get("reasoning"):
        return ["off"]
    by = m.get("thinkingLevelMap") or {}
    return [l for l in LEVELS if (by.get(l, "") is not None if l not in ("xhigh", "max") else by.get(l) is not None)]


files = lambda: sorted(os.path.relpath(os.path.join(d, f), HOME) for d, _, fs in os.walk(HOME) for f in fs)
before = files()
models, state, took, _, _ = asks()
check("P8 with nothing there the list is empty and no model is taken", models == [] and not state, models and len(models), state)

own = {"providers": {
    "lmstudio": {"baseUrl": "http://127.0.0.1:1234/v1", "api": "openai-completions", "apiKey": KEY, "models": [{"id": "google/gemma-4-e4b"}]},
    "qwen": {"baseUrl": "http://127.0.0.1:8767/v1", "api": "openai-completions", "apiKey": KEY, "headers": {"x-secret": KEY}, "models": [
        {"id": "qwen4-35b-a3b", "reasoning": True, "contextWindow": 1048576, "maxTokens": 32768, "input": ["text"],
         "thinkingLevelMap": {"off": "none", "minimal": None, "low": "low", "medium": None, "high": "high", "xhigh": "xhigh"}}]}}}
json.dump(own, open(f"{AGENT}/models.json", "w"))
models, state, took, said, _ = asks()
names = [f"{m['provider']}/{m['id']}" for m in models]
check("P1 those of models.json are listed, with provider, id, name, context and levels", names == ["lmstudio/google/gemma-4-e4b", "qwen/qwen4-35b-a3b"] and models[1]["contextWindow"] == 1048576, names)
note("a model whole", models[1])
note("P2 without one named it takes", state and f"{state['provider']}/{state['id']}", "P6 nothing listens at either")
check("P2 the first, where the settings have none", state and state["id"] == "google/gemma-4-e4b")
note("P4 the answer has the address", "127.0.0.1:1234" in said, "and the key", KEY in said, "by the fields", sorted({k for m in models for k in m}))
json.dump({"defaultProvider": "qwen", "defaultModel": "qwen4-35b-a3b"}, open(f"{AGENT}/settings.json", "w"))
_, state, took, _, levels = asks()
check("P2 the settings' own, where they have one", state and state["id"] == "qwen4-35b-a3b", state and state["id"])
check("P7 its levels can be worked out", works_out(models[1]) == levels, works_out(models[1]), levels)

json.dump({"anthropic": {"type": "api_key", "key": KEY}, "openai": {"type": "api_key", "key": KEY}, "google": {"type": "api_key", "key": KEY}}, open(f"{AGENT}/auth.json", "w"))
os.remove(f"{AGENT}/settings.json")
models, state, took, said, _ = asks()
by = {p: sum(m["provider"] == p for m in models) for p in {m["provider"] for m in models}}
note("with three keys", by, "in all", len(models), f"{len(said)} letters", "it takes", f"{state['provider']}/{state['id']}")
wrong = []
for m in models:
    if m["provider"] in ("anthropic", "openai", "google") and models.index(m) % 7 == 0:
        *_, levels = asks("--model", f"{m['provider']}/{m['id']}")
        if works_out(m) != levels:
            wrong.append((m["id"], works_out(m), levels, m.get("thinkingLevelMap")))
check("P7 nor of a model of a provider's otherwise", not wrong, wrong[:4])
times = [asks()[2] for _ in range(5)]
check("P5 within 3 s of the start", max(times) < 3, [round(t, 2) for t in times])
more = [f for f in files() if f not in before and not f.endswith(("models.json", "auth.json", "settings.json"))]
check("P5 no session is written, and nobody is asked", not [f for f in more if "sessions" in f] and not open(GUARD).read(), more[:8], open(GUARD).read()[:200])
p = Asked("--no-session", "--no-extensions", "--extension", f"{ROOT}/guard.js", "--no-approve", "--no-tools")
a = len(p.ask("get_available_models")["data"]["models"])
own["providers"]["qwen"]["models"].append({"id": "another"})
json.dump(own, open(f"{AGENT}/models.json", "w"))
b = len(p.ask("get_available_models")["data"]["models"])
p.close()
check("P3 a change is there in the next process alone", a == b and len(asks()[0]) == a + 1, a, b)
result()
