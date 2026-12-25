#!/usr/bin/env python3
"""EXP-20261225-eza3h0: Pi through a proxy that is made as the node's, by loopback and by a unix socket, on the host and in the
sandbox of spikes/33-confinement, for Anthropic's and OpenAI's protocols."""
import json, os, secrets, shutil, subprocess, sys, tempfile, time

from agent import HERE, HOME, ROOT, WORK, check, listening, model, note, port, result, start

from pi import AGENT, PI, Pi, kinds, reply, results

for f in ("socket.ts", "charge.ts", "route.ts"):
    shutil.copy(f"{HERE}/{f}", ROOT)
secret = secrets.token_hex(16)
MODELS = {"anthropic": "anthropic/claude-sonnet-5", "openai": "openai/gpt-5.5"}


def proxy(where, name, up):
    log = f"{ROOT}/{name}.jsonl"
    start("python3", f"{HERE}/proxy.py", str(where), secret, str(up), log, f"{ROOT}/{name}.state")
    listening(where) if isinstance(where, int) else [time.sleep(0.05) for _ in range(100) if not os.path.exists(where)]
    return lambda: [json.loads(l) for l in open(log)] if os.path.exists(log) else []


n, asked = model("model", "--key", "real-")
tcp = port()
via_tcp = proxy(tcp, "tcp", n)
recorder = port()
elsewhere = proxy(recorder, "elsewhere", n)


def at(base, home=HOME):
    d = f"{home}/.pi/agent"
    os.makedirs(d, exist_ok=True)
    json.dump({"providers": {"anthropic": {"baseUrl": f"{base}/{secret}/anthropic", "apiKey": "saarthi-proxied"},
                             "openai": {"baseUrl": f"{base}/{secret}/openai/v1", "apiKey": "saarthi-proxied"}}}, open(f"{d}/models.json", "w"))
    json.dump({"retry": {"baseDelayMs": 100}}, open(f"{d}/settings.json", "w"))


ASK = 'do: tool bash {"command": "echo through"} ;; echo'
error = lambda e: next((v["message"].get("errorMessage") for v in reversed(e) if v["type"] == "message_end" and v["message"].get("errorMessage")), e[0].get("error"))

# ---- the host, over loopback
at(f"http://127.0.0.1:{tcp}")
for provider, m in MODELS.items():
    k, a = len(via_tcp()), len(asked())
    p = Pi(f"host-tcp-{provider}", model=m, env={"HTTPS_PROXY": f"http://127.0.0.1:{recorder}", "HTTP_PROXY": f"http://127.0.0.1:{recorder}", "NO_PROXY": "127.0.0.1"})
    e = p.turn(ASK)
    check(f"P1 host, loopback, {provider}: a turn with a tool", reply(e) == "the tools said: through", reply(e) or error(e))
    note("what the proxy was sent", via_tcp()[k:][:1], "what the model was", [(x["path"], x["credential"], x["answer"]) for x in asked()[a:]])
    had = via_tcp()[k:]
    check(f"P2 one header has the dummy, {provider}", all(len(x["had"]) == 1 and "saarthi-proxied" in list(x["had"].values())[0] for x in had), had[0]["had"] if had else None)
    note("the built-in models are still there", sum(x["provider"] == provider for x in p.ask("get_available_models")["data"]["models"]))
    p.close()
note("asked for elsewhere, PI_OFFLINE set", sorted({x.get("connect") or x["path"] for x in elsewhere()}))
p = Pi("host-online", env={"PI_OFFLINE": "", "PI_SKIP_VERSION_CHECK": "", "HTTPS_PROXY": f"http://127.0.0.1:{recorder}", "NO_PROXY": "127.0.0.1"})
e = p.turn("do: say online")
time.sleep(2)
note("asked for elsewhere without it", sorted({x.get("connect") or x["path"] for x in elsewhere()}), reply(e))
p.close()
p = Pi("model-switch")
r = p.ask("set_model", provider="openai", modelId=MODELS["openai"].split("/")[1])
e = p.turn("do: say by the other one")
check("a session goes from one provider to the other", reply(e) == "by the other one" and asked()[-1]["path"].endswith("/responses"), asked()[-1]["credential"])

# ---- P7: the relay's own answers
for code in ("403", "502"):
    open(f"{ROOT}/tcp.state", "w").write(code)
    k = len(via_tcp())
    e = p.turn("do: say nothing")
    note(f"the relay says {code}", error(e), "requests", len(via_tcp()) - k, [x for x in kinds(e) if "retry" in x])
    check(f"P7 {code} " + ("ends the turn at once" if code == "403" else "is tried again"), (len(via_tcp()) - k == 1) == (code == "403") and "saarthi" in error(e))
os.unlink(f"{ROOT}/tcp.state")
# ---- P8
f = p.ask("get_state")["data"]["sessionFile"]
text = open(f).read()
said = [m for l in text.splitlines() if (m := json.loads(l).get("message") or {}).get("role") == "assistant" and m["stopReason"] == "stop"]
note("an answer in the file", {k: v for k, v in said[0].items() if k != "usage"})
check("P8 the request's id is not in the records, the answer's own is", "req_" not in text and '"responseId":' in text)
p.close()

p = Pi("charge", "--extension", f"{ROOT}/charge.ts")
e = p.turn(ASK)
rows = [json.loads(l) for l in open(p.ask("get_state")["data"]["sessionFile"])]
kept = [r["data"] for r in rows if r.get("customType") == "saarthi:request"]
note("what the extension kept", kept, "in the stream", [v["entry"]["data"] for v in e if v["type"] == "entry_appended"])
check("an extension can keep it, by the answer's own id", len(kept) == 2 and [k["message"] for k in kept] == [r["message"]["responseId"] for r in rows if (r.get("message") or {}).get("role") == "assistant"] and all(k["request"].startswith("req_") for k in kept))
p.close()

# ---- by an extension that reads the route from the environment, beside a login of the person's own
os.unlink(f"{AGENT}/models.json")
json.dump({p: {"type": "api_key", "key": "the-persons-own"} for p in MODELS}, open(f"{AGENT}/auth.json", "w"))
os.chmod(f"{AGENT}/auth.json", 0o600)
for name, more, env in (("alone", (), {}), ("with a key", (), {"KEYED": "1"}), ("with --api-key", ("--api-key", "saarthi-proxied"), {}), ("dropping", (), {"DROP": "1"})):
    k = len(via_tcp())
    p = Pi("route-" + name.replace(" ", "-"), "--extension", f"{ROOT}/route.ts", *more, env={"SAARTHI_API": f"http://127.0.0.1:{tcp}/{secret}", **env})
    e = p.turn("do: say routed")
    p.ask("set_model", provider="openai", modelId=MODELS["openai"].split("/")[1])
    e2 = p.turn("do: say routed too")
    had = [list(x["had"].values())[0] for x in via_tcp()[k:]]
    note(f"the route by an extension, {name}: answers", reply(e), reply(e2), "credentials that the proxy was sent", had)
    if name == "dropping":
        check("an extension can keep the person's own login from leaving Pi", reply(e) == "routed" and all("persons" not in h for h in had), had)
    if name == "alone":
        check("the route needs no file of the person's", reply(e) == "routed" and reply(e2) == "routed too")
        e = p.turn('do: tool bash {"command": "env | grep -c ' + secret + '; cat ~/.pi/agent/auth.json | head -c 80"} ;; echo')
        note("what a tool sees of the secret, and of the person's own login", results(e))
    p.close()
os.unlink(f"{AGENT}/auth.json")

# ---- the host, over a unix socket, by the extension
sock = f"{ROOT}/api.sock"
via_unix = proxy(sock, "unix", n)
at("http://saarthi.invalid")
for provider, m in MODELS.items():
    k = len(via_unix())
    p = Pi(f"host-unix-{provider}", "--extension", f"{ROOT}/socket.ts", model=m, env={"SAARTHI_API_SOCK": sock})
    e = p.turn(ASK)
    check(f"P3 host, unix socket by an extension, {provider}", reply(e) == "the tools said: through" and len(via_unix()) > k, reply(e) or error(e))
    if provider == "anthropic":
        j, t = len(p.seen), time.time()
        p.ask("prompt", message="do: slow 3 a long one")
        p.until(lambda v: v.get("type") == "message_update" and v["assistantMessageEvent"]["type"] == "text_delta", 10, j)
        first = time.time() - t
        p.until(lambda v: v.get("type") == "agent_settled", 10, j)
        check("the answer streams through it", first < 1.5 and time.time() - t > 2.5, f"{first:.1f}s to the first piece, {time.time() - t:.1f}s to the end")
        j = len(p.seen)
        p.ask("prompt", message="do: slow 20 a long one")
        p.until(lambda v: v.get("type") == "message_update" and v["assistantMessageEvent"]["type"] == "text_delta", 10, j)
        p.ask("abort")
        time.sleep(1)
        check("an abort reaches the model through it", asked()[-1]["answer"] == "hung up on")
    p.close()

# ---- in the sandbox that the node makes (mxc, through spikes/33-confinement/box)
box = subprocess.run(["nix", "build", "-f", f"{HERE}/../33-confinement/tools.nix", "box", "--no-link", "--print-out-paths"], check=True, capture_output=True, text=True).stdout.split()[-1]


def boxed(network):
    """How `box` is started with a state directory of its own; `network` is open, none or a proxy's URL."""
    state = tempfile.mkdtemp(prefix="s.", dir=ROOT)
    for d in ("home", "tmp"):
        os.makedirs(f"{state}/{d}")

    def spawn(cmd, env, cwd, **kw):
        shutil.copy(f"{ROOT}/socket.ts", state)
        json.dump({"readonly": ["/nix/store"], "readwrite": [state, WORK], "denied": [], "network": network, "cwd": cwd,
                   "env": {"PATH": "/usr/bin:/bin", "HOME": f"{state}/home", "TMPDIR": f"{state}/tmp", "TERM": "dumb", "LANG": "en_US.UTF-8", "USER": "tester", **env}},
                  open(f"{state}/policy.json", "w"))
        return start(f"{box}/bin/box", f"{state}/policy.json", "--", *cmd, cwd=ROOT, **kw)

    return state, spawn


def inside(name, network, base, *more, sock_too=False, env={}, provider="anthropic", program=()):
    state, spawn = boxed(network)
    at(base, f"{state}/home")
    env, log = dict(env), None
    if sock_too:
        env["SAARTHI_API_SOCK"] = f"{state}/tmp/api.sock"
        log = proxy(env["SAARTHI_API_SOCK"], name, n)
        more = ("--extension", f"{state}/socket.ts", *more)
    p = Pi(name, *more, env=env, spawn=spawn, model=MODELS[provider], program=program)
    e = p.turn(ASK, 40)
    r = reply(e), error(e), open(p.err).read()[-300:]
    p.close()
    return r


r = inside("box-open-tcp", "open", f"http://127.0.0.1:{tcp}")
note("open egress, loopback closed, over loopback", r)
check("P4 in today's sandbox the loopback proxy is out of reach", r[0] != "the tools said: through")
r = inside("box-open-unix", "open", "http://saarthi.invalid", sock_too=True)
check("in today's sandbox, by a unix socket and the extension", r[0] == "the tools said: through", r)
r = inside("box-none-unix", "none", "http://saarthi.invalid", sock_too=True)
check("with no network at all, by a unix socket and the extension", r[0] == "the tools said: through", r)
k = len(via_tcp())
r = inside("box-list-tcp", f"http://127.0.0.1:{tcp}", f"http://127.0.0.1:{tcp}")
note("egress denied but for the proxy's port", r, via_tcp()[k:][:2])
check("P5 with egress denied but for that one port, over loopback: Pi asks the port to tunnel to itself", r[0] != "the tools said: through" and via_tcp()[k:][0].get("connect") == f"127.0.0.1:{tcp}")
r = inside("box-list-tcp-no-proxy", f"http://127.0.0.1:{tcp}", f"http://127.0.0.1:{tcp}", env={"NO_PROXY": "127.0.0.1", "no_proxy": "127.0.0.1"})
note("the same with NO_PROXY", r)
unset = [x for v in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy") for x in ("-u", v)]
r = inside("box-list-tcp-unset", f"http://127.0.0.1:{tcp}", f"http://127.0.0.1:{tcp}", program=("/usr/bin/env", *unset))
check("P5 and without the variables that mxc sets", r[0] == "the tools said: through", r)
r = inside("box-list-unix", f"http://127.0.0.1:{recorder}", "http://saarthi.invalid", sock_too=True)
check("P5 with an egress proxy of its own on the port, by the unix socket", r[0] == "the tools said: through", r)

# ---- P6
env = subprocess.run(f"curl -s -m 5 -o /dev/null -w '%{{http_code}}' http://127.0.0.1:{tcp}/wrong/anthropic/v1/messages", shell=True, capture_output=True, text=True).stdout
note("another process of the Mac without the secret gets", env)
check("P6 the path's secret keeps others out", env == "403")
at(f"http://127.0.0.1:{tcp}")
p = Pi("reads-secret")
e = p.turn('do: tool bash {"command": "grep -c ' + secret + ' ~/.pi/agent/models.json"} ;; echo')
note("the session itself reads its secret in models.json", results(e))
p.close()
result()
