#!/usr/bin/env python3
"""EXP-20261228-0230a4: what Pi, Claude Code and Codex say on their streams while their model does not answer. The stand-in model of
35-pi stands behind a door that is silent, goes away or refuses, for the first requests of a session. No account, no other host.

    quiet.py [<agent>...] [--only <case>...] [--long]     CLAUDE, PI and CODEX name the programs"""
import http.client, http.server, json, os, socket, sys, threading, time, uuid

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../35-pi"))
from agent import HOME, OUT, ROOT, WORK, Lines, confined, model

n, asked = model()
args = sys.argv[1:]
LONG = "--long" in args
only = args[args.index("--only") + 1:] if "--only" in args else []
agents = [a for a in args if a in ("pi", "claude", "codex")] or ["pi", "claude", "codex"]
TEXT = "do: slow 12 one two three four five six"
# What is done to each request with the prompt in it; the last goes on for all after it.
CASES = {
    "well": ["ok"],
    "silent": ["silent"],
    "silent after its first words": ["begun"],
    "gone before a word": ["gone", "ok"],
    "gone in the middle": ["cut", "ok"],
    "gone for good": ["gone", "shut"],
    "429 twice": [429, 429, "ok"],
    "529 twice": [529, 529, "ok"],
    "429 for good": [429],
    # Nothing is wrong: it reads for 70 s, with signs of life as servers send them, or thinks for as long and shows none of it.
    "reads a long prompt": ["reads"],
    "thinks unseen": ["thinks"],
}
SECS = {"reads a long prompt": 100, "thinks unseen": 100, "silent": 900 if LONG else 100, "silent after its first words": 900 if LONG else 100, "gone for good": 150, "429 for good": 150}


class Door(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, how, log):
        self.how, self.count, self.log = how, 0, log
        super().__init__(("127.0.0.1", 0), Through)

    def handle_error(self, *_):
        pass


class Through(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def hang_up(self):
        self.close_connection = True
        try:
            self.connection.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass

    def do_GET(self):
        self.do_POST()

    def do_POST(self):
        size = self.headers.get("content-length")
        if size is None and "chunked" in self.headers.get("transfer-encoding", ""):
            body = b""
            while k := int(self.rfile.readline(), 16):
                body += self.rfile.read(k)
                self.rfile.readline()
            self.rfile.readline()
        else:
            body = self.rfile.read(int(size or 0))
        d = self.server
        how = "ok"
        if b"do: " in body:
            how = d.how[min(d.count, len(d.how) - 1)]
            d.count += 1
        d.log(f"request {self.command} {self.path.split('?')[0]}: {how}")
        if how == "shut":
            return self.hang_up()
        if how == "silent":
            while self.connection.recv(1):
                pass
            return d.log("the agent hung up")
        if how == "gone":
            time.sleep(5)
            d.log("the server goes")
            return self.hang_up()
        if isinstance(how, int):
            kind = {429: "rate_limit_error", 529: "overloaded_error"}[how]
            data = json.dumps({"type": "error", "error": {"type": kind, "message": f"stand-in says {how}", "code": kind}}).encode()
            self.send_response(how)
            for k, v in {"content-type": "application/json", "content-length": str(len(data))}.items():
                self.send_header(k, v)
            self.end_headers()
            return self.wfile.write(data)
        if how == "thinks" and not self.path.split("?")[0].endswith("/completions"):
            return self.thinks()
        up = http.client.HTTPConnection("127.0.0.1", n)
        up.request(self.command, self.path, body, {k: v for k, v in self.headers.items() if k.lower() not in ("host", "transfer-encoding", "content-length", "connection")})
        r = up.getresponse()
        self.send_response(r.status)
        for k, v in r.getheaders():
            if k.lower() not in ("transfer-encoding", "connection", "date", "server"):
                self.send_header(k, v)
        self.send_header("connection", "close")
        self.end_headers()
        self.close_connection = True
        for _ in range(7 if how in ("reads", "thinks") else 0):
            self.wfile.write(b'event: ping\ndata: {"type": "ping"}\n\n' if "messages" in self.path else b": still here\n\n")
            self.wfile.flush()
            time.sleep(10)
        most, events = {"begun": 3, "cut": 12}.get(how), 0
        try:
            while line := r.readline():
                self.wfile.write(line)
                self.wfile.flush()
                events += line == b"\n"
                if events == most:
                    d.log(f"after {events} events the server {'says no more' if how == 'begun' else 'goes'}")
                    if how == "begun":
                        while self.connection.recv(1):
                            pass
                        return d.log("the agent hung up")
                    return self.hang_up()
        except OSError:
            d.log("the agent hung up")


def thinks(self):
    """An answer by hand: a thought that is announced, 70 s of nothing but pings, and a word."""
    def e(kind, **d):
        self.wfile.write(f"event: {kind}\ndata: {json.dumps({'type': kind, **d})}\n\n".encode())
        self.wfile.flush()
    self.send_response(200)
    self.send_header("content-type", "text/event-stream")
    self.send_header("connection", "close")
    self.end_headers()
    self.close_connection = True
    use = {"input_tokens": 9, "output_tokens": 9, "total_tokens": 18}
    if "messages" in self.path:
        e("message_start", message={"id": "msg_t", "type": "message", "role": "assistant", "model": "m", "content": [], "stop_reason": None, "stop_sequence": None, "usage": use})
        e("content_block_start", index=0, content_block={"type": "thinking", "thinking": "", "signature": ""})
        for _ in range(7):
            e("ping")
            time.sleep(10)
        e("content_block_delta", index=0, delta={"type": "signature_delta", "signature": "c2lnbmVk"})
        e("content_block_stop", index=0)
        e("content_block_start", index=1, content_block={"type": "text", "text": ""})
        e("content_block_delta", index=1, delta={"type": "text_delta", "text": "thought"})
        e("content_block_stop", index=1)
        e("message_delta", delta={"stop_reason": "end_turn", "stop_sequence": None}, usage=use)
        return e("message_stop")
    r = {"id": "resp_t", "object": "response", "created_at": 1, "model": "m", "status": "in_progress", "output": []}
    think = {"id": "rs_t", "type": "reasoning", "summary": []}
    say = {"id": "msg_t", "type": "message", "role": "assistant", "status": "completed", "content": [{"type": "output_text", "text": "thought", "annotations": []}]}
    e("response.created", sequence_number=0, response=r)
    e("response.output_item.added", sequence_number=1, output_index=0, item=think)
    time.sleep(70)
    e("response.output_item.done", sequence_number=2, output_index=0, item=think)
    e("response.output_item.added", sequence_number=3, output_index=1, item={**say, "status": "in_progress", "content": []})
    e("response.output_item.done", sequence_number=4, output_index=1, item=say)
    e("response.completed", sequence_number=5, response={**r, "status": "completed", "output": [think, say], "usage": {**use, "input_tokens_details": {"cached_tokens": 0}, "output_tokens_details": {"reasoning_tokens": 5}}})


Through.thinks = thinks


def pi(base, env):
    at = f"{HOME}/pi-{uuid.uuid4().hex[:6]}"
    os.makedirs(at)
    # As a person has it who runs a model themselves.
    own = {"baseUrl": f"{base}/v1", "api": "openai-completions", "apiKey": "k", "models": [{"id": "stand-in"}]}
    json.dump({"providers": {"own": own}}, open(f"{at}/models.json", "w"))
    cmd = [os.environ["PI"], "--mode", "rpc", "--no-extensions", "--no-approve", "--model", "own/stand-in"]
    return cmd, {"PI_OFFLINE": "1", "PI_CODING_AGENT_DIR": at, **env}, [{"id": "p", "type": "prompt", "message": TEXT}], lambda v: v.get("type") == "agent_settled"


def claude(base, env):
    at = f"{HOME}/claude-{uuid.uuid4().hex[:6]}"
    os.makedirs(at)
    json.dump({"hasCompletedOnboarding": True}, open(f"{at}/.claude.json", "w"))
    more = ["--include-partial-messages"] if os.environ.get("PARTIAL") else []
    cmd = [os.environ["CLAUDE"], "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--session-id", str(uuid.uuid4()), "--model", "claude-sonnet-5-6", *more]
    env = {"CLAUDE_CONFIG_DIR": at, "CLAUDE_CODE_OAUTH_TOKEN": "a-token-that-is-none", "ANTHROPIC_BASE_URL": base, "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_TMPDIR": f"{ROOT}/tmp", **env}
    return cmd, env, [{"type": "user", "message": {"role": "user", "content": TEXT}}], lambda v: v.get("type") == "result"


def codex(base, env):
    at = f"{HOME}/codex-{uuid.uuid4().hex[:6]}"
    os.makedirs(at)
    say = {"model": '"gpt-5.5"', "model_provider": '"own"', "check_for_update_on_startup": "false", "analytics.enabled": "false",
           "model_providers.own": f'{{name="own", base_url="{base}/v1", env_key="K", wire_api="responses"}}'}
    cmd = [os.environ["CODEX"], "app-server", *(a for k, v in say.items() for a in ("-c", f"{k}={v}"))]
    first = [{"id": "h", "method": "initialize", "params": {"clientInfo": {"name": "saarthi", "title": "saarthi", "version": "0"}, "capabilities": {"experimentalApi": True}}},
             {"method": "initialized"}, {"id": "t", "method": "thread/start", "params": {"cwd": WORK, "approvalPolicy": "untrusted", "sandbox": "danger-full-access"}}]
    return cmd, {"CODEX_HOME": at, "K": "k", **env}, first, lambda v: v.get("method") == "turn/completed"


def short(v):
    """A line of the stream, without what is long and says nothing here."""
    s = json.dumps(v)
    kind = v.get("type") or v.get("method") or "answer"
    if kind == "system":
        kind += f":{v.get('subtype')}"
    if kind == "message_update":
        kind += ":" + v["assistantMessageEvent"]["type"]
    if kind == "stream_event":
        kind += ":" + v["event"]["type"]
    tells = any(w in s.lower() for w in ("retry", "error", "reconnect", "overload"))
    return kind, s[:700] if tells else ""


def one(agent, case):
    lines, lock, start = [], threading.Lock(), time.time()

    def log(kind, more="", who="server"):
        with lock:
            lines.append((round(time.time() - start, 1), who, kind, more))
    door = Door(CASES[case], log)
    threading.Thread(target=door.serve_forever, daemon=True).start()
    cmd, env, first, over = {"pi": pi, "claude": claude, "codex": codex}[agent](f"http://127.0.0.1:{door.server_port}", {})
    p = Lines(f"{agent}-{case.replace(' ', '-')}", cmd, env, WORK, confined)
    for v in first:
        p.say(v)
    if agent == "codex":
        r, _ = p.until(lambda v: v.get("id") == "t", 30)
        p.say({"id": "s", "method": "turn/start", "params": {"threadId": r["result"]["thread"]["id"], "input": [{"type": "text", "text": TEXT}]}})
    start, at, end = time.time(), 0, time.time() + SECS.get(case, 60)
    log("the prompt")
    ended = False
    while time.time() < end and not ended:
        v, at = p.until(lambda v: True, 1, at)
        if v:
            log(*short(v), who="agent")
            ended = over(v)
        elif p.p.poll() is not None:
            log("the process is gone", who="agent")
            break
    p.p.kill()
    p.p.wait()
    door.shutdown()
    door.server_close()
    print(f"\n== {agent}: {case} ({'it ended' if ended else 'cut off here'} after {round(time.time() - start)} s)")
    before = None
    for t, who, kind, more in lines:
        if (who, kind) != before or more:
            print(f"{t:7} {who:6} {kind} {more}")
        before = (who, kind)
    longest = max((b[0] - a[0], a[0]) for a, b in zip(lines, lines[1:] + [(round(time.time() - start, 1),)]) if True)
    print(f"        the longest without a line: {round(longest[0], 1)} s, from {longest[1]} s", flush=True)
    json.dump({"agent": agent, "case": case, "ended": ended, "lines": lines}, open(f"{OUT}/{agent}-{case.replace(' ', '-')}.json", "w"))


threads = [threading.Thread(target=one, args=(a, c)) for a in agents for c in CASES if not only or c in only]
# Three at a time: other work is under way on this machine.
running = []
for t in threads:
    while len([r for r in running if r.is_alive()]) >= 3:
        time.sleep(0.2)
    t.start()
    running.append(t)
for t in threads:
    t.join()
