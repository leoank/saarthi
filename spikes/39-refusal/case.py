#!/usr/bin/env python3
"""EXP-20261225-qemdsq: one session of the installed Claude Code against a stand-in for the API that refuses in one way.
case.py <way> <place> <headless|terminal> <out dir> [option=value ...] writes <way>-<place>-<mode>.json and, for a terminal,
the screens beside it. No request leaves the machine: a macOS sandbox denies it, and what is tried is noted by a proxy.
place: first, tool (after a tool call), agent (an agent's second request, the main session served), all (whoever asks, from
the first request), late (whoever asks, after a tool call), both (an agent's second request, and from then on whoever asks),
helpers (claude's own requests, the session served). Options: quiet=<s with nothing sent after the end>, bg=1 (the
agent in the background), helpers=1 (titles and suggestions on), judge=1 (only auto mode's classifier is refused), watch=1 (CLAUDE_CODE_RETRY_WATCHDOG), text=1 (the agent says something first),
warm=<n prompts answered before anything is refused>."""
import fcntl, glob, hashlib, http.server, json, os, pty, re, select, shutil, signal, socket, socketserver, struct, subprocess, sys, tempfile, termios, threading, time, uuid

WAY, PLACE, MODE, OUT = sys.argv[1:5]
OPT = dict(a.split("=", 1) for a in sys.argv[5:])
CLAUDE = os.environ.get("CLAUDE") or re.search(r"exec (/nix/store/\S+/bin/claude) \"\$@\"", open(shutil.which("claude")).read())[1]
WORDS = "saarthi: the project demo has used its 30% of the account work for this week. An admin can raise it in saarthi; it starts anew on Mon 4 Jan 00:00."
# `held<seconds>` refuses nobody: the request gets no byte for so long, and then its answer.
HELD = int(WAY[4:]) if WAY.startswith("held") else 0
PATIENCE = 1500 if HELD else 400
now = int(time.time())
UNIFIED = {f"anthropic-ratelimit-unified-{k}": str(v) for k, v in {
    "status": "rejected", "reset": now + 7200, "representative-claim": "five_hour", "5h-status": "rejected", "5h-utilization": "1.0",
    "5h-reset": now + 7200, "7d-status": "allowed", "7d-utilization": "0.4", "7d-reset": now + 300000, "overage-status": "rejected",
    "overage-disabled-reason": "org_level_disabled", "fallback-percentage": "0.5"}.items()}
WAYS = {  # status, the error's type, headers
    "400": (400, "invalid_request_error", {}), "401": (401, "authentication_error", {}), "402": (402, "billing_error", {}),
    "402sure": (402, "billing_error", {"x-should-retry": "false", "retry-after": "3600"}),
    "403": (403, "permission_error", {}), "403plain": (403, None, {}),
    "429": (429, "rate_limit_error", {}), "429after5": (429, "rate_limit_error", {"retry-after": "5"}),
    "429after3600": (429, "rate_limit_error", {"retry-after": "3600"}),
    "429unified": (429, "rate_limit_error", {**UNIFIED, "retry-after": "7200", "x-should-retry": "true"}),
    "429no": (429, "rate_limit_error", {"x-should-retry": "false"}), "429billing": (429, "billing_error", {}),
    "429gateway": (429, "billing_error", {"x-should-retry": "false", "retry-after": "3600"}),
    "529": (529, "overloaded_error", {}), "529no": (529, "overloaded_error", {"x-should-retry": "false"}),
    "sse0": (200, "rate_limit_error", {}), "sse": (200, "rate_limit_error", {}), "ssebilling": (200, "billing_error", {}),
    "ssedone": (200, "billing_error", {})}  # after a whole block of text
root = os.path.realpath(tempfile.mkdtemp(prefix="rf."))
cfg, home, work, shims = f"{root}/cfg", f"{root}/home", f"{root}/work", f"{root}/shims"
for d in (cfg, home, work, shims):
    os.makedirs(d)
t0, warm = time.time(), 0
at = lambda: round(time.time() - t0, 2)
asked, hooks, elsewhere, notes = [], [], [], []
refusing = "warm" not in OPT


def blocks(m):
    c = m.get("content")
    return [{"type": "text", "text": c}] if isinstance(c, str) else c or []


def who(q):
    """Whose request it is, the step of its turn, and the last thing it was told."""
    ms, system = q.get("messages") or [], json.dumps(q.get("system") or "")
    texts = [b["text"] for m in ms if m["role"] == "user" for b in blocks(m) if b.get("type") == "text"]
    last = texts[-1] if texts else ""
    step, prompt, told = 0, "", ""
    for m in reversed(ms):
        if m["role"] != "user":
            continue
        for b in reversed(blocks(m)):
            if b.get("type") == "tool_result":
                step, told = step + 1, told or json.dumps(b.get("content"))
            elif b.get("type") == "text" and not prompt and (w := re.search(r"TASK-\w+|AGENT-JOB|<task-notification>", b["text"])):
                prompt = w[0]
                told = told or (b["text"][b["text"].find(prompt):] if prompt.startswith("<") else "")
        if prompt:
            break
    if "SUGGESTION MODE" in last:
        return "suggestion", 0, prompt, ""
    if not q.get("tools") or not prompt:
        kind = "classifier" if re.search("classifier|security monitor", system) else "title" if "title" in system else "other"
        return kind, step, prompt, ""
    return ("agent" if any("AGENT-JOB" in t for t in texts) and not any("TASK-" in t for t in texts) else "main"), step, prompt, told


def refused(kind, step):
    if not refusing:
        return False
    if OPT.get("judge"):
        return kind == "classifier"
    return {"first": kind == "main", "tool": kind == "main" and step > 0, "agent": kind == "agent" and step > 0, "all": True,
            "helpers": kind not in ("main", "agent"), "both": late.is_set() or (kind == "agent" and step > 0),
            "late": late.is_set() or (kind == "main" and step > 0)}[PLACE]


late = threading.Event()


class Api(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("content-length") or 0))
        path = self.path.split("?")[0]
        q = json.loads(body) if body[:1] == b"{" else {}
        row = {"t": at(), "path": path, "dummy": self.headers.get("authorization") == "Bearer saarthi-proxied" and not self.headers.get("x-api-key")}
        if path != "/v1/messages":
            asked.append(row | {"kind": "not messages"})
            return self.reply(404, {}, {"type": "error", "error": {"type": "not_found_error", "message": "not here"}})
        kind, step, prompt, told = who(q)
        no = refused(kind, step)
        row |= {"body": hashlib.sha256(body).hexdigest()[:12], "kind": kind, "step": step, "prompt": prompt, "model": q.get("model"), "stream": bool(q.get("stream")), "betas": len((self.headers.get("anthropic-beta") or "").split(",")), "fields": len(q), "try": self.headers.get("x-stainless-retry-count"), "refused": no}
        if told and kind == "main":
            row["told"] = told[:1500]
        if kind == "other":
            row["last"] = json.dumps(q["messages"][-1:])[:300]
        asked.append(row)
        for t in q.get("tools") or []:
            if t["name"] in ("Agent", "Task") and not any("agent tool" in n for n in notes):
                notes.append(f"agent tool {t['name']}: {sorted(t['input_schema']['properties'])}")
        if no and HELD:
            row["held"] = True
            self.connection.settimeout(1)
            end = time.time() + HELD
            while time.time() < end:
                try:
                    if self.connection.recv(1, socket.MSG_PEEK) == b"":
                        row["given up"] = at()
                        return
                except TimeoutError:
                    pass
        elif no:
            late.set()
            status, sort, headers = WAYS[WAY]
            if sort is None:
                return self.reply(status, {"content-type": "text/plain"}, WORDS)
            error = {"type": "error", "error": {"type": sort, "message": WORDS}}
            if status != 200:
                return self.reply(status, headers, error)
            events = self.begin(q) + ([] if WAY == "sse0" else [
                ("content_block_start", {"index": 0, "content_block": {"type": "text", "text": ""}}),
                ("content_block_delta", {"index": 0, "delta": {"type": "text_delta", "text": "The beginning of an answer that is cut"}})])
            if WAY == "ssedone":
                events.append(("content_block_stop", {"index": 0}))
            return self.stream(events + [("error", error)])
        content = self.answer(kind, step, prompt, told)
        stop = "tool_use" if content[-1]["type"] == "tool_use" else "end_turn"
        if not q.get("stream"):
            return self.reply(200, {}, {"id": f"msg_{uuid.uuid4().hex[:20]}", "type": "message", "role": "assistant", "model": q.get("model"), "content": content,
                                        "stop_reason": stop, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}})
        events = self.begin(q)
        for i, b in enumerate(content):
            if b["type"] == "text":
                start, delta = {"type": "text", "text": ""}, {"type": "text_delta", "text": b["text"]}
            else:
                start, delta = {**b, "input": {}}, {"type": "input_json_delta", "partial_json": json.dumps(b["input"])}
            events += [("content_block_start", {"index": i, "content_block": start}), ("content_block_delta", {"index": i, "delta": delta}), ("content_block_stop", {"index": i})]
        self.stream(events + [("message_delta", {"delta": {"stop_reason": stop, "stop_sequence": None}, "usage": {"output_tokens": 1}}), ("message_stop", {})])

    do_GET = do_HEAD = do_POST

    def begin(self, q):
        return [("message_start", {"message": {"id": f"msg_{uuid.uuid4().hex[:20]}", "type": "message", "role": "assistant", "model": q.get("model"), "content": [],
                                               "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}})]

    def answer(self, kind, step, prompt, told):
        text = lambda t: [{"type": "text", "text": t}]
        call = lambda name, **i: {"type": "tool_use", "id": f"toolu_{uuid.uuid4().hex[:20]}", "name": name, "input": i}
        if kind == "classifier":
            return text("<block>no</block>")
        if kind == "agent":
            said = text("The agent has found the first half.") if OPT.get("text") else []
            return said + [call("Bash", command="echo from the agent", description="Say a word")] if step == 0 else text("the agent is done")
        if kind != "main":
            return text("run the tests")
        if prompt == "TASK-SECOND":
            return text("the second prompt is answered")
        if prompt == "<task-notification>":
            return text("the main session has heard of the agent")
        if step == 0 and prompt == "TASK-TOOL":
            cmd = "touch /private/tmp/refusal-probe-never" if OPT.get("judge") else "echo a word"
            return [call("Bash", command=cmd, description="Say a word")]
        if step == 0 and prompt == "TASK-AGENT":
            more = {"run_in_background": bool(OPT.get("bg"))}
            return [call("Agent", description="Look for a word", prompt="AGENT-JOB: look for a word", subagent_type="general-purpose", **more)]
        return text("the main session goes on")

    def stream(self, events):
        self.reply(200, {"content-type": "text/event-stream"}, "".join(f"event: {k}\ndata: {json.dumps({'type': k, **v} if k != 'error' else v)}\n\n" for k, v in events))

    def reply(self, code, headers, body):
        body = (body if isinstance(body, str) else json.dumps(body)).encode()
        self.send_response(code)
        for k, v in ({"content-type": "application/json", "request-id": "req_standin"} | headers | {"content-length": str(len(body))}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(body)

    def address_string(self):
        return "unix"

    def log_message(self, *_):
        pass


class Hook(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        b = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        row = {"t": at(), "name": b["hook_event_name"], "of the session": b["session_id"] == SID}
        if row["name"] in ("StopFailure", "Stop", "SubagentStop", "Notification"):
            row |= {k: v for k, v in b.items() if k in ("error", "error_details", "last_assistant_message", "message", "notification_type", "agent_id", "background_tasks")}
        hooks.append(row)
        self.send_response(200), self.send_header("Content-Type", "application/json"), self.send_header("Content-Length", "2")
        self.end_headers(), self.wfile.write(b"{}")

    def log_message(self, *_):
        pass


class Elsewhere(http.server.BaseHTTPRequestHandler):
    def do_CONNECT(self):
        elsewhere.append(self.path)
        self.send_error(403)

    do_GET = do_POST = do_CONNECT

    def log_message(self, *_):
        pass


class Unix(socketserver.ThreadingUnixStreamServer):
    daemon_threads, request_queue_size = True, 64


api, hook, proxy = Unix(f"{root}/api.sock", Api), http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hook), http.server.ThreadingHTTPServer(("127.0.0.1", 0), Elsewhere)
events = "SessionStart UserPromptSubmit PreToolUse PostToolUse Notification Stop SubagentStop SessionEnd StopFailure".split()
allow = ["Agent"] if OPT.get("judge") else ["Agent", "Bash"]
settings = {"hooks": {e: [{"hooks": [{"type": "http", "url": f"http://127.0.0.1:{hook.server_port}/hook", "timeout": 60}]}] for e in events}, "permissions": {"allow": allow}}
json.dump(settings, open(f"{cfg}/settings.json", "w"))
json.dump({"claudeAiOauth": {"accessToken": "sk-ant-oat01-invented", "refreshToken": "sk-ant-ort01-invented", "expiresAt": 4102444800000,
                             "scopes": ["user:inference", "user:profile"], "subscriptionType": "max"}}, open(f"{cfg}/.credentials.json", "w"))
json.dump({"hasCompletedOnboarding": True, "theme": "dark", "projects": {work: {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}}}, open(f"{cfg}/.claude.json", "w"))
# The machine's keychain is not to be asked: who looks there is noted and finds nothing.
open(f"{shims}/security", "w").write(f"#!/bin/sh\necho \"$1\" >> {root}/keychain\nexit 44\n")
os.chmod(f"{shims}/security", 0o755)
subprocess.run(["git", "init", "-q", work], check=True)
kept = lambda: {f: hashlib.sha256(open(f"{cfg}/{f}", "rb").read()).hexdigest()[:12] if os.path.exists(f"{cfg}/{f}") else None for f in (".credentials.json", "settings.json")}
before = kept()
SID = str(uuid.uuid4())
env = {"HOME": home, "USER": os.environ["USER"], "PATH": f"{shims}:{os.environ['PATH']}", "TERM": "xterm-256color", "LANG": "C.UTF-8", "CLAUDE_CONFIG_DIR": cfg,
       "CLAUDE_CODE_OAUTH_TOKEN": "saarthi-proxied", "ANTHROPIC_UNIX_SOCKET": f"{root}/api.sock", "ANTHROPIC_BASE_URL": "http://api.anthropic.com",
       "HTTPS_PROXY": f"http://127.0.0.1:{proxy.server_port}", "HTTP_PROXY": f"http://127.0.0.1:{proxy.server_port}", "NO_PROXY": "127.0.0.1"}
if OPT.get("watch"):
    env["CLAUDE_CODE_RETRY_WATCHDOG"] = "1"
args = ["--permission-mode", "auto", "--session-id", SID]
if OPT.get("helpers"):
    env |= {"CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION": "1", "DISABLE_NON_ESSENTIAL_MODEL_CALLS": ""}
    args += ["--prompt-suggestions"] if MODE == "headless" else []
if MODE == "headless":
    args = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", *args]
box = '(version 1)(allow default)(deny network-outbound (remote ip "*:*"))(allow network-outbound (remote ip "localhost:*"))'
cmd = ["/usr/bin/sandbox-exec", "-p", box, CLAUDE, *args]
FIRST = {"first": "TASK-FIRST say a word", "all": "TASK-FIRST say a word", "tool": "TASK-TOOL say a word with a tool", "late": "TASK-TOOL say a word with a tool", "agent": "TASK-AGENT let an agent look",
         "both": "TASK-AGENT let an agent look", "helpers": "TASK-FIRST say a word"}[PLACE]
SECOND = "TASK-SECOND say another word"
screens, stream, titles = {}, [], []


def until(what, patience):
    end = time.time() + patience
    while time.time() < end:
        if x := what():
            return x
        pump(0.1)
    return None


if MODE == "terminal":
    import pyte
    COLS, ROWS = 150, 60
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(work)
        os.execve(cmd[0], cmd, env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
    screen = pyte.Screen(COLS, ROWS)
    drawn = pyte.ByteStream(screen)
    # Asked for by a program at its start, and nothing a screen draws.
    strange = re.compile(rb"\x1b\[[<>=][0-9;]*[a-zA-Z]|\x1b\[\?[0-9;]*\$p")

    def pump(t):
        if select.select([fd], [], [], t)[0]:
            try:
                came = os.read(fd, 65536)
                titles.extend((at(), w.decode(errors="replace")) for w in re.findall(rb"\x1b\][02];([^\x07\x1b]*)", came))
                drawn.feed(strange.sub(b"", came))
            except OSError:
                time.sleep(t)

    shown = lambda: "\n".join(l.rstrip() for l in screen.display if l.strip())

    def say(text):
        os.write(fd, text.encode())
        until(lambda: None, 0.7)
        os.write(fd, b"\r")

    ended = lambda n: ([h for h in hooks if h["name"] in ("Stop", "StopFailure") and not h.get("agent_id")] + [None] * n)[n - 1]
else:
    p = subprocess.Popen(cmd, env=env, cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(f"{root}/err", "w"), text=True, start_new_session=True)
    pid = p.pid

    def read():
        for line in p.stdout:
            if line.startswith("{"):
                stream.append({"t": at()} | json.loads(line))

    threading.Thread(target=read, daemon=True).start()
    pump = time.sleep

    def say(text):
        p.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": text}}) + "\n"), p.stdin.flush()

    ended = lambda n: ([m for m in stream if m["type"] == "result"] + [None] * n)[n - 1]

one = ended


def ended(n):
    """The end of turn n. An agent's refusal is over when the main session has been told of it and is done with that."""
    if PLACE not in ("agent", "both") or n > 1:
        return one(n + warm if n == 1 else n)
    first = next((a["t"] for a in asked if a.get("refused")), None)
    heard = first and next((a["t"] for a in asked if a["kind"] == "main" and a["t"] > first and a["prompt"] != "TASK-SECOND"), None)
    ends = [h for h in hooks if h["name"] in ("Stop", "StopFailure") and not h.get("agent_id")] if MODE == "terminal" else [m for m in stream if m["type"] == "result"]
    return heard and next((e for e in ends if e["t"] >= heard), None)


for s in (api, hook, proxy):
    threading.Thread(target=s.serve_forever, daemon=True).start()
r = {"way": WAY, "place": PLACE, "mode": MODE, "options": OPT}
try:
    if MODE == "terminal":
        until(lambda: "\u276f" in shown(), 60)
        until(lambda: None, 2)
        screens["start"] = shown()
    for i in range(int(OPT.get("warm", 0))):
        say("TASK-WARM say a word")
        until(lambda: one(i + 1), 60), until(lambda: None, 2)
    warm, refusing = int(OPT.get("warm", 0)), True
    said = at()
    say(FIRST)
    if MODE == "terminal" and not until(lambda: ended(1), 6):
        screens["after 6 s"] = shown()
        if not until(lambda: ended(1), 40):
            screens["after 46 s"] = shown()
    end = until(lambda: ended(1), PATIENCE)
    over = end["t"] if end else at()
    # What else is told of it, an agent in the background among it.
    until(lambda: None, 8 if OPT.get("bg") else 3)
    began = next((a["t"] for a in asked if a.get("refused")), said)
    r |= {"ended": bool(end), "seconds": round(over - began, 1), "tries": len([a for a in asked if a.get("refused") and a["kind"] in ("main", "agent")])}
    if MODE == "terminal":
        screens["the end"] = shown()
    if OPT.get("quiet"):
        n, since = len(asked), at()
        until(lambda: None, float(OPT["quiet"]))
        r["asked while quiet"] = [a for a in asked[n:]]
    refusing, n = False, len([h for h in hooks if h["name"] in ("Stop", "StopFailure") and not h.get("agent_id")]) if MODE == "terminal" else len([m for m in stream if m["type"] == "result"])
    k = len(asked)
    say(SECOND)
    good = lambda: any(a.get("prompt") == "TASK-SECOND" and a["kind"] == "main" for a in asked[k:]) and ended(n + 1)
    r["second goes through"] = bool(until(good, 25))
    if MODE == "terminal":
        until(lambda: None, 1)
        screens["the second"] = shown()
        if not r["second goes through"]:  # something is in the way of the prompt
            os.write(fd, b"\x1b"), until(lambda: None, 1), say(SECOND)
            r["second after an escape"] = bool(until(good, 25))
            screens["after an escape"] = shown()
finally:
    try:
        os.killpg(pid, signal.SIGTERM)
        for _ in range(50):
            if os.waitpid(pid, os.WNOHANG)[0]:
                break
            pump(0.1)
        else:
            os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, ChildProcessError, PermissionError):
        pass

lines = []
for f in glob.glob(f"{cfg}/projects/*/**/*.jsonl", recursive=True):
    for line in open(f):
        d = json.loads(line)
        text = "\n".join(b.get("text", "") for b in blocks(d.get("message") or {}) if b.get("type") == "text")
        if d.get("isApiErrorMessage") or d.get("subtype") in ("api_error", "informational", "warning"):
            lines.append({"agent": "/subagents/" in f, "type": d["type"], "text": text or d.get("content"),
                          **{k: v for k, v in d.items() if re.search("rror|tatus|retry|level|subtype", k)}})
r |= {"asked": asked, "hooks": [h for h in hooks if h["name"] not in ("PreToolUse", "PostToolUse", "UserPromptSubmit", "SessionStart")], "lines": lines, "notes": notes,
      "stream": [{k: v for k, v in m.items() if k not in ("uuid", "session_id", "usage", "modelUsage", "tools", "slash_commands")} for m in stream
                 if m["type"] in ("result", "rate_limit_event") or m.get("subtype") in ("api_retry", "api_error", "task_notification") or m.get("error") or (m["type"] == "user" and "tool_result" in json.dumps(m) and PLACE == "agent")],
      "elsewhere": sorted(set(elsewhere)), "all with the dummy": all(a["dummy"] for a in asked), "keychain": sorted(set(open(f"{root}/keychain").read().split())) if os.path.exists(f"{root}/keychain") else [],
      "files as before": {k: v == before[k] for k, v in kept().items()}, "screens": screens, "titles": titles, "words": WORDS}
if MODE == "headless":
    r["stderr"] = open(f"{root}/err").read()[-500:]
name = "-".join([WAY, PLACE, MODE, *(f"{k}{v}" for k, v in OPT.items())])
text = json.dumps(r, indent=1, ensure_ascii=False).replace(root, "<root>").replace(SID, "<session>")
open(f"{OUT}/{name}.json", "w").write(text + "\n")
shutil.rmtree(root, ignore_errors=True)
print(name, "ended" if r.get("ended") else "NOT ENDED", r.get("seconds"), "s, tries", r.get("tries"), "second", r.get("second goes through"), flush=True)
