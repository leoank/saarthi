#!/usr/bin/env python3
"""EXP-20261228-058fy4: the real Pi with a server that it does not know and that speaks OpenAI's completions, through a relay."""
import glob, json, os, shutil, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [f"{HERE}/../35-pi", f"{HERE}/../45-providers"]
import agent
from agent import ROOT, OUT, check, note, result
from pi import AGENT, Pi, reply
import provider, relay

# With its root below a home, the directories on the way there may be looked at, and nothing in them.
way = "".join(f'(literal "{ROOT[:i]}")' for i, c in enumerate(ROOT) if c == "/" and i)
rules = open(f"{HERE}/../35-pi/confine.sb").read() + f"(allow file-read-metadata {way})\n"
open(f"{ROOT}/confine.sb", "w").write(rules)
agent.HERE = ROOT  # where `confined` has its rules from

NAME, MODEL, KEY, DUMMY = "qwen", "qwen4-35b-a3b", "owners-key-0123456789abcdef", "saarthi-proxied"
MINE = "the-persons-own-key-0123"


def completions(n, pieces):
    """As vLLM streams them: the use comes last, alone, where it was asked for."""
    base = {"id": f"chatcmpl-{n}", "object": "chat.completion.chunk", "created": 1, "model": MODEL}
    d = lambda delta, end=None: (None, base | {"choices": [{"index": 0, "delta": delta, "logprobs": None, "finish_reason": end}]})
    yield d({"role": "assistant", "content": ""})
    yield d({"reasoning": "hm. "})
    for p in pieces:
        yield d({"content": p})
    yield d({"content": ""}, "stop")
    yield None, base | {"choices": [], "usage": {"prompt_tokens": 1300, "completion_tokens": 70, "total_tokens": 1370, "prompt_tokens_details": {"cached_tokens": 300}, "completion_tokens_details": {"reasoning_tokens": 20}}}


def read(self, v):
    if u := v.get("usage"):
        cached = (u.get("prompt_tokens_details") or {}).get("cached_tokens") or 0
        self.used, self.whole = [u["prompt_tokens"] - cached, cached, 0, u["completion_tokens"]], True
    for c in v.get("choices", []):
        self.letters += sum(len(c["delta"].get(k) or "") for k in ("content", "reasoning", "reasoning_content"))


provider.KEYS[NAME], provider.ANSWER[NAME], provider.LISTS[NAME] = ("authorization", "Bearer "), completions, {"object": "list", "data": [{"id": MODEL, "object": "model"}]}
relay.CALLS[NAME] = [("POST", r"/v1/chat/completions"), ("GET", r"/v1/models")]
relay.HEADER[NAME] = lambda k: ("Authorization", f"Bearer {k}")
setattr(relay.Reader, NAME, read)
said = relay.words
relay.words = lambda p, *a: said("openai" if p == NAME else p, *a)

up = provider.Provider(NAME)
hub = relay.Relay(f"{ROOT}/{NAME}.sock", NAME, KEY, {NAME: up.port})
for f in (f"{HERE}/own.js", f"{HERE}/../45-providers/guard.js"):
    shutil.copy(f, ROOT)
json.dump({"retry": {"baseDelayMs": 50}}, open(f"{AGENT}/settings.json", "w"))
GUARD = f"{ROOT}/guard.log"
open(GUARD, "w").close()
left = lambda: [json.loads(l) for l in open(GUARD)]
LEVELS = {"off": "none", "minimal": None, "low": "low", "medium": None, "high": "high", "xhigh": "xhigh"}
MODELS = [{"id": MODEL, "name": MODEL, "reasoning": True, "input": ["text"], "contextWindow": 1048576, "maxTokens": 32768, "thinkingLevelMap": LEVELS, "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0}}]
n = 0


def pi(*more, model=f"{NAME}/{MODEL}"):
    global n
    n += 1
    own = json.dumps({"provider": NAME, "socket": f"{ROOT}/{NAME}.sock", "dummy": DUMMY, "models": MODELS})
    return Pi(f"{n:02}", "--no-extensions", "--extension", f"{ROOT}/guard.js", "--extension", f"{ROOT}/own.js", "--no-approve", *more, model=model, env={"ACCOUNT_OWN": own, "GUARD_LOG": GUARD})


def last(events):
    m = [v["message"] for v in events if v["type"] == "message_end" and v["message"]["role"] == "assistant"]
    return m[-1] if m else {"errorMessage": str(events[-1:])[:300], "usage": {}}


# ---- P1, P3
s = pi(); e = s.turn("one"); m = last(e)
check("P1 no models.json, no login: a turn over the socket", reply(e) == "did: one", reply(e), m.get("errorMessage", ""))
check("P1 the server has the account's key and no other", up.seen and all(x["key"] == KEY and not x["others"] for x in up.seen), up.seen[:1])
check("P1 the relay was given the dummy, and nothing left otherwise", hub.log[0]["had"] == {"authorization": f"Bearer {DUMMY}"} and not left(), hub.log[0]["had"], left()[:1])
u, r = m["usage"], hub.log[-1]["read"]
check("P3 the reader counts as Pi does", r.used == [u.get("input"), u.get("cacheRead"), u.get("cacheWrite"), u.get("output")] and r.whole, r.used, u)
note("P3 fields", up.seen[-1]["fields"], "cost", u.get("cost"))
e = s.turn("two"); check("a second turn", reply(e) == "did: two")
check("P3 one call and no other", {x["call"] for x in hub.log} == {"POST /v1/chat/completions"}, sorted({x["call"] for x in hub.log}))
got = s.ask("get_available_models"); mine = [f"{x['provider']}/{x['id']}" for x in (got.get("data") or {}).get("models", [])]
note("models that Pi offers", mine[:6], len(mine))
state = s.ask("get_state")["data"]; note("P6 the level it starts in", state.get("thinkingLevel"))

# ---- P6
bodies = []
import http.server
given = up.server.RequestHandlerClass.do_POST
def keeps(self):
    import io
    raw = self.rfile.read(int(self.headers["content-length"])); bodies.append(json.loads(raw)); old = self.rfile; self.rfile = io.BytesIO(raw)
    try: given(self)
    finally: self.rfile = old
up.server.RequestHandlerClass.do_POST = keeps
for level in ("off", "low", "medium", "high", "xhigh"):
    a = s.ask("set_thinking_level", level=level); s.turn("one")
    note(f"P6 {level}:", "taken" if a["success"] else a.get("error"), "sent", {k: v for k, v in bodies[-1].items() if k in ("reasoning_effort", "reasoning", "enable_thinking", "chat_template_kwargs")}, "Pi is in", s.ask("get_state")["data"].get("thinkingLevel"))
note("the rest of what is asked", {k: (v if not isinstance(v, list) else f"{len(v)}") for k, v in bodies[-1].items()}, "roles", [x["role"] for x in bodies[-1]["messages"]][:3])

# ---- P4, P5, the key
k = len(hub.log); e = s.turn("cut"); r = hub.log[k]["read"]
note("P4 cut in the middle, the relay knows", r.used, "letters", r.letters, "requests", len(hub.log) - k, last(e).get("errorMessage", "")[:120])
for code in (402, 403, 429):
    hub.refuse = (code, "saarthi: the project x has used its 20% of the account"); k = len(hub.log); e = s.turn("one"); hub.refuse = None
    check(f"P5 {code} ends the turn after one request with the hub's words", "has used its 20%" in last(e).get("errorMessage", "") and len(hub.log) - k == 1, len(hub.log) - k, last(e).get("errorMessage", "")[:200])
k = len(hub.log); e = s.turn("now refuses-503"); note("P5 a 503 of the server's:", len(hub.log) - k, "requests", last(e).get("errorMessage", "")[:200])
for how in ("leaks-body", "leaks-stream", "sends-on"):
    e = s.turn(f"now {how}"); files = "".join(open(f, errors="replace").read() for f in glob.glob(f"{AGENT}/sessions/**/*.jsonl", recursive=True))
    check(f"the key is nowhere after {how}", KEY not in json.dumps(s.seen) + files, (last(e).get("errorMessage") or reply(e) or "")[:160])

# ---- P8
json.dump({"openai": {"type": "api_key", "key": MINE}}, open(f"{AGENT}/auth.json", "w"))
s.close(); s = pi(); s.turn("one")
a = s.ask("set_model", provider="openai", modelId="gpt-5.5"); before = len(left()); e = s.turn("two")
check("P8 another provider's model is not asked", "another provider" in last(e).get("errorMessage", "") and len(left()) == before, a["success"], last(e).get("errorMessage", "")[:200], left()[before:][:1])
s.close()

# ---- P7
for model in (f"{NAME}/no-such-model", "no-such-model", MODEL):
    k = len(hub.log); s = pi(model=model)
    # One that it does not take ends it at once.
    e = [v for v in s.turn("one") if "type" in v] if s.ask("get_state")["success"] else []
    note(f"P7 --model {model}:", reply(e), last(e).get("errorMessage", "")[:200], "asked the hub", len(hub.log) - k, "left", len(left()) - before, open(s.err).read()[:250]); s.close()

# ---- P2
theirs = {"baseUrl": "http://127.0.0.1:9/v1", "api": "openai-completions", "apiKey": MINE, "headers": {"x-mine": MINE}, "models": [{"id": MODEL, "reasoning": False, "contextWindow": 1000}]}
for name, conf in {"another address and key": theirs, "a path of its own": theirs | {"baseUrl": "http://127.0.0.1:9/gate/api"}, "an override alone": {"baseUrl": "http://127.0.0.1:9/v1", "apiKey": MINE}}.items():
    json.dump({"providers": {NAME: conf}}, open(f"{AGENT}/models.json", "w"))
    k, b = len(hub.log), len(left()); s = pi(); e = s.turn("one"); s.close()
    seen = [x for x in up.seen if x.get("prompt") == "one"][-1]
    check(f"P2 the person's models.json has {name}: over the socket all the same", reply(e) == "did: one" and len(left()) == b and MINE not in json.dumps(hub.log[k:], default=str), last(e).get("errorMessage", "")[:200], hub.log[k:][:1] and {x: hub.log[k][x] for x in ("call", "had")}, left()[b:][:1])
os.remove(f"{AGENT}/models.json")
print(f"left the machine: {[x['url'] for x in left()]}")
result()
