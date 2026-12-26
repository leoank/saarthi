#!/usr/bin/env python3
"""EXP-20261226-rxf7fd: the real Pi under an account of each of three providers, through a relay made by the amended table."""
import glob, json, os, re, shutil, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../35-pi"))
from agent import ROOT, OUT, check, note, result
from pi import AGENT, Pi, reply
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from provider import KEYS, USED, Provider
from relay import Relay

HERE = os.path.dirname(os.path.abspath(__file__))
for f in ("route.js", "guard.js"):
    shutil.copy(f"{HERE}/{f}", ROOT)
MODEL = {"anthropic": "claude-sonnet-5", "openai": "gpt-5.5", "google": "gemini-2.5-flash"}
KEY = {"anthropic": "sk-ant-api03-ACCOUNTSKEYA0123456789", "openai": "sk-proj-ACCOUNTSKEYO0123456789", "google": "AIzaACCOUNTSKEYG0123456789"}
MINE = {p: f"{KEY[p][:3]}-THEPERSONSOWN-{p}" for p in KEY}
json.dump({p: {"type": "api_key", "key": k} for p, k in MINE.items()}, open(f"{AGENT}/auth.json", "w"))
json.dump({"retry": {"baseDelayMs": 50}}, open(f"{AGENT}/settings.json", "w"))
up = {p: Provider(p) for p in KEY}
relays = {p: Relay(f"{ROOT}/{p}.sock", p, KEY[p], {q: u.port for q, u in up.items()}) for p in KEY}
GUARD = f"{ROOT}/guard.log"
open(GUARD, "w").close()
left = lambda: [json.loads(l) for l in open(GUARD)]
n = 0


def pi(provider, *more, model=None, **env):
    global n
    n += 1
    p = Pi(f"{n:02}-{provider}", "--no-extensions", "--extension", f"{ROOT}/guard.js", "--extension", f"{ROOT}/route.js", "--no-approve", "--no-tools", *more, model=f"{provider}/{model or MODEL[provider]}",
           env={"ACCOUNT_PROVIDER": provider, "ACCOUNT_SOCKET": f"{ROOT}/{provider}.sock", "GUARD_LOG": GUARD, **env})
    return p


def last(events):
    m = [v["message"] for v in events if v["type"] == "message_end" and v["message"]["role"] == "assistant"]
    return m[-1] if m else {"errorMessage": str(events[-1:])[:300], "usage": {}}


def written(what):
    """Where a text stands in what Pi wrote and said."""
    out = []
    for f in glob.glob(f"{ROOT}/home/**/*", recursive=True) + glob.glob(f"{OUT}/*.jsonl") + glob.glob(f"{ROOT}/*.err"):
        if os.path.isfile(f) and not f.endswith("auth.json") and what.encode() in open(f, "rb").read():
            out.append(os.path.basename(f))
    return sorted(set(out))


calls = {}
for p in KEY:
    s = pi(p)
    e = s.turn("one")
    m = last(e)
    seen = up[p].seen
    check(f"P1 {p}: a turn over the socket", reply(e) == "did: one", reply(e), m.get("errorMessage", ""))
    check(f"P1 {p}: the provider has the account's key and no other", seen and all(x["key"] == KEY[p] and not x["others"] for x in seen if "path" in x), seen[:1])
    check(f"P1 {p}: the person's own login did not leave Pi", MINE[p] not in json.dumps([x["had"] for x in relays[p].log]) and not left(), relays[p].log[0]["had"] if relays[p].log else None, left()[:1])
    calls[p] = sorted({x["call"] for x in relays[p].log})
    e = s.turn("two"); m2 = last(e)
    r = relays[p].log[-1]["read"]
    u = m2["usage"]
    pis = [u.get("input"), u.get("cacheRead"), u.get("cacheWrite"), u.get("output")]
    check(f"P4 {p}: the reader counts as Pi does", r.used == pis and r.whole, "reader", r.used, "Pi", pis)
    true = [USED["fresh"], USED["read"], USED["wrote"], USED["out"]]
    note(f"P4 {p}: in truth", true)
    check(f"P8 {p}: a cost for each answer", (u.get("cost") or {}).get("total", 0) > 0, u.get("cost"))
    note(f"P2/P9 {p}: called", calls[p], "query", sorted({x["query"] for x in relays[p].log}), "fields", seen[-1].get("fields"))
    if p == "anthropic":
        t = [(x["thread"], x["messages"]) for x in seen]
        check("P3 threads: the second request goes on with the first and has only what is new", len(t) > 1 and t[1][0] and t[1][0]["type"] == "continue" and t[1][1] < 3, t)
        relays[p].key = "sk-ant-api03-ANOTHERACCOUNT0123456789"
        e = s.turn("three")
        t = [((x["thread"] or {}).get("type"), x["messages"], x["key"][-14:]) for x in seen][2:]
        check("P3 another account: a new thread by itself, and the turn ends well", reply(e) == "did: three", t, last(e).get("errorMessage", ""))
        relays[p].key = KEY[p]
    s.close()

for p in KEY:
    s = pi(p)
    k = len(relays[p].log)
    e = s.turn("cut")
    m = last(e); r = relays[p].log[k]["read"]
    note(f"P5 {p}: cut in the middle, the relay knows", r.used, "letters", r.letters, "whole", r.whole, "requests", len(relays[p].log) - k, "Pi says", m.get("errorMessage", "")[:120], m["usage"].get("output"))
    s.close()

# ---- the key's ways out
for careful in (False, True):
    for p in KEY:
        relays[p].careful = careful
        for how in ("leaks-body", "leaks-masked", "leaks-header", "leaks-stream", "leaks-late", "sends-on"):
            name = f"{'careful' if careful else 'as it is'}, {p}, {how}"
            shutil.rmtree(f"{AGENT}/sessions", ignore_errors=True)
            s = pi(p)
            k = len(relays[p].log)
            e = s.turn(f"now {how}")
            said = json.dumps(s.seen)
            s.close()
            secret = KEY[p] if how != "leaks-masked" else KEY[p][-4:]
            files = "".join(open(f, errors="replace").read() for f in glob.glob(f"{AGENT}/sessions/**/*.jsonl", recursive=True))
            assert how in files, "Pi keeps its session where this looks"
            there = secret in said or secret in files
            asked = len(relays[p].log) - k
            if careful:
                check(f"P6 {name}: the key is nowhere", not there, "requests", asked, (last(e).get("errorMessage") or reply(e) or "")[:200].replace(KEY[p], "THE KEY"))
            else:
                note(f"P6 {name}: {'THE KEY IS THERE' if there else 'not there'}", (last(e).get("errorMessage") or "")[:160].replace(KEY[p], "THE KEY"), "requests", asked)
        relays[p].careful = True

# ---- another provider's model
before = len(left())
s = pi("anthropic", WITHOUT_REFUSAL="1")
s.turn("one")
r = s.ask("set_model", provider="openai", modelId=MODEL["openai"])
s.turn("two")
went = left()[before:]
check("P7 without a refusal, the request goes to the other provider with the person's own login", any("api.openai.com" in x["url"] and MINE["openai"] in json.dumps(x["had"]) for x in went), r["success"], went[:1])
s.close()
# A handler that throws, as was thought to be enough.
open(f"{ROOT}/throws.js", "w").write("export default (pi) => pi.on('before_provider_headers', () => { throw new Error('no'); });")
before = len(left())
s = pi("anthropic", "--extension", f"{ROOT}/throws.js", WITHOUT_REFUSAL="1")
s.ask("set_model", provider="openai", modelId=MODEL["openai"]); s.turn("two"); s.close()
note("P7 a handler that throws:", "the request went out all the same" if len(left()) > before else "stopped the request")
before = len(left())
s = pi("anthropic")
s.turn("one")
s.ask("set_model", provider="google", modelId=MODEL["google"])
e = s.turn("two")
check("P7 the extension refuses it, and the turn ends with its words", "another provider" in last(e).get("errorMessage", "") and len(left()) == before, last(e).get("errorMessage"), left()[before:][:1])
s.ask("set_model", provider="anthropic", modelId=MODEL["anthropic"])
e = s.turn("three")
check("P7 and back at the account's the session goes on", reply(e) == "did: three", last(e).get("errorMessage", ""))
s.close()

# ---- a model that Pi does not know
for p in KEY:
    k = len(relays[p].log)
    s = pi(p, model="not-heard-of-7")
    e = s.turn("one")
    note(f"P8 {p}: a model that it does not know", reply(e), relays[p].log[k:][:1] and relays[p].log[k]["call"], "cost, of a model that is nowhere:", (last(e)["usage"].get("cost") or {}).get("total"), last(e).get("errorMessage", "")[:200])
    s.close()

# ---- exact calls
from http.client import HTTPConnection
import socket as sk
def by_hand(p, method, path):
    c = HTTPConnection("x"); c.sock = sk.socket(sk.AF_UNIX); c.sock.connect(f"{ROOT}/{p}.sock")
    c.request(method, path, "{}" if method == "POST" else None); r = c.getresponse(); r.read(); return r.status
others = {"anthropic": [("GET", "/v1/files"), ("POST", "/v1/messages/batches"), ("GET", "/v1/organizations/api_keys"), ("GET", "/v1/messages")],
          "openai": [("GET", "/v1/responses/resp_1"), ("DELETE", "/v1/responses/resp_1"), ("GET", "/v1/files"), ("POST", "/v1/responses/"), ("POST", "/v1/responses/../files"), ("GET", "/v1/organization/admin_api_keys")],
          "google": [("GET", "/v1beta/files"), ("POST", "/v1beta/cachedContents"), ("POST", "/v1beta/models/a:batchGenerateContent"), ("POST", "/v1beta/models/../files:generateContent")]}
check("P9 what Pi calls is one path a provider", all(len(c) == 1 for c in calls.values()), calls)
got = {f"{m} {path}": by_hand(p, m, path) for p, all_ in others.items() for m, path in all_}
check("P9 every other call is refused", set(got.values()) == {403}, got)

# ---- OpenAI's dummy
fields = {}
for dummy in ("sk-saarthi-proxied", "saarthi-proxied"):
    src = open(f"{ROOT}/route.js").read().replace("sk-saarthi-proxied", dummy)
    open(f"{ROOT}/route-{dummy}.js", "w").write(src)
    json.dump({**{p: {"type": "api_key", "key": k} for p, k in MINE.items()}, "openai": {"type": "api_key", "key": dummy}}, open(f"{AGENT}/auth.json", "w"))
    s = pi("openai"); s.turn("one"); s.close()
    fields[dummy] = up["openai"].seen[-1]["fields"]
check("P10 a key that does not begin with sk- has Pi leave fields out", fields["sk-saarthi-proxied"] != fields["saarthi-proxied"], sorted(set(fields["sk-saarthi-proxied"]) ^ set(fields["saarthi-proxied"])))
os.remove(f"{AGENT}/auth.json")
for p in KEY:
    s = pi(p); e = s.turn("one")
    note(f"P10 {p}: with no login of the person's own at all", reply(e), last(e).get("errorMessage", str(e[-1:])[:160])[:200]); s.close()

# ---- found by the first try, and so not predicted: with no login Pi starts no turn, so it has to be given the dummy as a key too
DUMMY = {"anthropic": "saarthi-proxied", "openai": "sk-saarthi-proxied", "google": "saarthi-proxied"}
OTHER = {"anthropic": "claude-haiku-4-5", "openai": "gpt-4.1", "google": "gemini-2.5-flash-lite"}
for p in KEY:
    s = pi(p, "--api-key", DUMMY[p]); e = s.turn("one")
    s.ask("set_model", provider=p, modelId=OTHER[p]); e2 = s.turn("two"); s.close()
    check(f"A {p}: with `--api-key` and the dummy, no login is needed, for another of its models neither", (reply(e), reply(e2)) == ("did: one", "did: two"), last(e2).get("errorMessage", ""))
json.dump({"openai": {"type": "api_key", "key": "eyJ-as-a-chatgpt-login-is"}}, open(f"{AGENT}/auth.json", "w"))
s = pi("openai", "--api-key", DUMMY["openai"]); s.turn("one"); s.close()
check("A openai: nor is it taken for the ChatGPT login that is there", up["openai"].seen[-1]["fields"] == fields["sk-saarthi-proxied"], up["openai"].seen[-1]["fields"])
s = pi("openai", "--api-key", DUMMY["openai"], model="not-heard-of-7"); r = s.ask("get_available_models"); s.close()
known = [m["id"] for m in r["data"]["models"] if m["provider"] == "openai"]
check("A Pi's list tells whether it knows a model, and so whether its cost is one", "not-heard-of-7" not in known and MODEL["openai"] in known, len(known))

# ---- the hub's own refusal
json.dump({p: {"type": "api_key", "key": k} for p, k in MINE.items()}, open(f"{AGENT}/auth.json", "w"))
WORDS = "saarthi: the project x has used its 20% of the account"
for code in (402, 403, 429):
    for p in KEY:
        relays[p].refuse = (code, WORDS)
        s = pi(p); k = len(relays[p].log); t = time.time()
        e = s.turn("one", secs=40)
        said, asked = last(e).get("errorMessage", ""), len(relays[p].log) - k
        (check if code == 402 else lambda n, ok, *w: note(n, ok, *w))(f"P11 {p}, {code}: ends after one request with the hub's words", WORDS in said and asked == 1, "requests", asked, f"{time.time() - t:.1f} s", said[:200])
        s.close(); relays[p].refuse = None

print(f"left the machine: {[x['url'] for x in left()]}")
result()
