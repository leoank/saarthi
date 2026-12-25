#!/usr/bin/env python3
"""EXP-20261225-fwr6am: a session on a setup token and one on the machine's own login, in one configuration directory. Both
credentials are invented, the API is a stand-in on a unix socket, and whatever claude sends elsewhere meets a proxy that notes
the host and refuses. A session on a login does not go by the socket, so it gets a proxy that takes the API's place behind a
certificate of our own. `two_ways.py` starts itself under the deployed `saarthi run`; five turns, none of which reaches a model.
`two_ways.py left` is the one on the login alone, `two_ways.py dry` the way it goes with curl in claude's place."""
import hashlib, http.server, json, os, shutil, socketserver, ssl, subprocess, sys, tempfile, threading, time

ME = os.path.realpath(__file__)
if os.environ.get("EXP37") is None:
    out = os.environ.get("OUT") or os.path.join(os.environ.get("YAJNA_RUN_DIR") or tempfile.mkdtemp(), "out.log")
    env = {k: os.environ[k] for k in ("HOME", "USER", "PATH")} | {"TERM": "xterm-256color", "LANG": "C.UTF-8", "EXP37": out}
    subprocess.run(["saarthi", "run", "--command", ME, "--", *sys.argv[1:]], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print(open(out).read(), end="")
    sys.exit()

out = open(os.environ["EXP37"], "w")
root = os.path.realpath(tempfile.mkdtemp(prefix="tw37.", dir="/tmp"))
conf, work = f"{root}/config", f"{root}/target/live-work-37"
os.makedirs(conf), os.makedirs(work)
NAMES = {"sk-ant-oat01-the-login": "the login", "sk-ant-oat01-the-token": "the token"}
seen, hosts, refuse = [], [], set()


def say(*a):
    print(*a, file=out, flush=True)


class Api(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("content-length", 0)))
        auth = (self.headers.get("authorization") or "").removeprefix("Bearer ")
        name = NAMES.get(auth, auth or "nothing") + (" and an x-api-key" if self.headers.get("x-api-key") else "")
        asked = json.loads(body or "{}")
        text = json.dumps(asked.get("messages", ""))
        side = next((w for w in ("LEFT", "RIGHT", "THIRD", "FOURTH", "FIFTH") if w in text and w == max((w for w in ("LEFT", "RIGHT", "THIRD", "FOURTH", "FIFTH")), key=text.rfind)), "?")
        seen.append({"at": time.time(), "by": name, "for": side, "path": self.path.split("?")[0], "had": "LEFT" in text})
        if name in refuse:
            return self.reply(401, "application/json", json.dumps({"type": "error", "error": {"type": "authentication_error", "message": "OAuth token has expired."}}))
        if "messages" not in self.path or "count" in self.path:
            return self.reply(404, "application/json", "{}")
        time.sleep(1.5)  # so that two at once are at once
        if not asked.get("stream"):
            return self.reply(200, "application/json", json.dumps({"id": "msg_1", "type": "message", "role": "assistant", "model": asked.get("model"),
                "content": [{"type": "text", "text": "ok"}], "stop_reason": "end_turn", "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}))
        ev = [("message_start", {"message": {"id": f"msg_{len(seen)}", "type": "message", "role": "assistant", "model": asked.get("model"), "content": [],
                                             "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}}),
              ("content_block_start", {"index": 0, "content_block": {"type": "text", "text": ""}}),
              ("content_block_delta", {"index": 0, "delta": {"type": "text_delta", "text": "ok"}}),
              ("content_block_stop", {"index": 0}),
              ("message_delta", {"delta": {"stop_reason": "end_turn", "stop_sequence": None}, "usage": {"output_tokens": 1}}),
              ("message_stop", {})]
        self.reply(200, "text/event-stream", "".join(f"event: {k}\ndata: {json.dumps({'type': k, **v})}\n\n" for k, v in ev))

    def do_GET(self):
        self.do_POST()

    def reply(self, code, kind, text):
        self.send_response(code)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(text.encode())))
        self.end_headers()
        self.wfile.write(text.encode())

    def address_string(self):
        return "unix"

    def log_message(self, *a):
        pass


class Elsewhere(http.server.BaseHTTPRequestHandler):
    def do_CONNECT(self):
        hosts.append(self.path)
        self.send_error(403)

    def do_GET(self):
        hosts.append(self.path)
        self.send_error(403)

    do_POST = do_GET

    def log_message(self, *a):
        pass


class Instead(Elsewhere):
    """For the session on the login: what goes to the API over TLS ends here."""

    def do_CONNECT(self):
        if self.path != "api.anthropic.com:443":
            return super().do_CONNECT()
        self.wfile.write(b"HTTP/1.1 200 OK\r\n\r\n")
        try:
            tls = trust.wrap_socket(self.connection, server_side=True)
            Api(tls, self.client_address, self.server)
        except OSError as e:
            hosts.append(f"{self.path}: {e}")
        self.close_connection = True


def certificate():
    """One of our own for the API's name, and the authority that signed it."""
    run = lambda *a, i=None: subprocess.run(["openssl", *a], check=True, capture_output=True, input=i)
    run("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=exp37", "-keyout", f"{root}/ca.key", "-out", f"{root}/ca.pem",
        "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign")
    run("req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=api.anthropic.com", "-keyout", f"{root}/api.key", "-out", f"{root}/api.csr")
    open(f"{root}/ext", "w").write("subjectAltName=DNS:api.anthropic.com\nextendedKeyUsage=serverAuth\n")
    run("x509", "-req", "-in", f"{root}/api.csr", "-CA", f"{root}/ca.pem", "-CAkey", f"{root}/ca.key", "-set_serial", "1", "-days", "2",
        "-extfile", f"{root}/ext", "-out", f"{root}/api.pem")
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    c.load_cert_chain(f"{root}/api.pem", f"{root}/api.key")
    return c


class Unix(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True


sock = f"{root}/api.sock"
threading.Thread(target=Unix(sock, Api).serve_forever, daemon=True).start()
proxy = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Elsewhere)
threading.Thread(target=proxy.serve_forever, daemon=True).start()
trust = certificate()
instead = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Instead)
threading.Thread(target=instead.serve_forever, daemon=True).start()
login = f"{conf}/.credentials.json"


def signed_in(expires):
    json.dump({"claudeAiOauth": {"accessToken": "sk-ant-oat01-the-login", "refreshToken": "sk-ant-ort01-the-login", "expiresAt": expires,
                                 "scopes": ["user:inference", "user:profile"], "subscriptionType": "max"}}, open(login, "w"))
    return hashlib.sha256(open(login, "rb").read()).hexdigest()


def turn(word, token, *more, wait=60):
    env = {k: os.environ[k] for k in ("HOME", "USER", "PATH", "TERM", "LANG")} | {
        "CLAUDE_CONFIG_DIR": conf, "ANTHROPIC_UNIX_SOCKET": sock, "ANTHROPIC_BASE_URL": "http://api.anthropic.com",
        "HTTPS_PROXY": f"http://127.0.0.1:{proxy.server_port}", "HTTP_PROXY": f"http://127.0.0.1:{proxy.server_port}"}
    if token:
        env["CLAUDE_CODE_OAUTH_TOKEN"] = "sk-ant-oat01-the-token"
    else:  # as the machine's own: nothing of ours but the proxy
        for name in ("ANTHROPIC_UNIX_SOCKET", "ANTHROPIC_BASE_URL"):
            del env[name]
        env |= {"NODE_EXTRA_CA_CERTS": f"{root}/ca.pem", "HTTPS_PROXY": f"http://127.0.0.1:{instead.server_port}"}
    cmd = ["claude", "-p", "--output-format", "json", "--model", "haiku", *more, "--", f"The word is {word}."]
    try:
        r = subprocess.run(cmd, env=env, cwd=work, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=wait)
    except subprocess.TimeoutExpired:
        return {"result": f"still at it after {wait} s"}
    try:
        d = json.loads(r.stdout)
        return {"result": d.get("result"), "error": d.get("is_error"), "session": d.get("session_id")}
    except ValueError:
        return {"result": (r.stdout + r.stderr)[-300:]}


def told(name, since, elsewhere, before):
    mine = seen[since:]
    say(f"-- {name}")
    for word in ("LEFT", "RIGHT", "THIRD", "FOURTH", "FIFTH", "?"):
        by = [s["by"] for s in mine if s["for"] == word]
        if by:
            say(f"   requests for {word}: {len(by)}, with {sorted(set(by))} to {sorted({s['path'] for s in mine if s['for'] == word})}")
    say(f"   sent elsewhere: {sorted(set(hosts[elsewhere:]))}")
    say(f"   the login's file is as before: {hashlib.sha256(open(login, 'rb').read()).hexdigest() == before}")


try:
    say(subprocess.run(["claude", "--version"], capture_output=True, text=True).stdout.strip())
    before, got = signed_in(4102444800000), {}
    if sys.argv[1:] == ["dry"]:
        r = subprocess.run(["curl", "-sS", "--cacert", f"{root}/ca.pem", "-x", f"http://127.0.0.1:{instead.server_port}", "-H", "authorization: Bearer sk-ant-oat01-the-login",
                            "-d", '{"stream":true,"messages":"LEFT"}', "https://api.anthropic.com/v1/messages"], capture_output=True, text=True)
        say(r.stdout[:200], r.stderr)
        told("curl", 0, 0, before)
        sys.exit()
    if sys.argv[1:] == ["left"]:
        r = turn("LEFT", False)
        told("LEFT on the login", 0, 0, before)
        say(f"   {r['result']!r}")
        sys.exit()
    both = [threading.Thread(target=lambda w=w, t=t: got.update({w: turn(w, t)})) for w, t in (("LEFT", False), ("RIGHT", True))]
    [t.start() for t in both], [t.join() for t in both]
    told("two at once: LEFT on the login, RIGHT on the token", 0, 0, before)
    times = {w: [s["at"] for s in seen if s["for"] == w and s["path"].endswith("messages")] for w in ("LEFT", "RIGHT")}
    if all(times.values()):
        say(f"   apart by {abs(times['LEFT'][0] - times['RIGHT'][0]):.2f} s, and each takes 1.5; {({w: g['result'] for w, g in got.items()})}")
    n, h = len(seen), len(hosts)
    third = turn("THIRD", True, "--resume", got["LEFT"].get("session") or "")
    told("LEFT's session gone on with, on the token", n, h, before)
    say(f"   the same session {third.get('session') == got['LEFT'].get('session')}, what was said before is sent {any(s['had'] for s in seen[n:])}, {third['result']!r}")
    before, n, h = signed_in(1000000000000), len(seen), len(hosts)
    refuse.add("the token")
    r = turn("FOURTH", True)
    told("the login expired, the token refused by the API", n, h, before)
    say(f"   it ends with {r}"[:300])
    n, h = len(seen), len(hosts)
    r = turn("FIFTH", False)
    told("the login expired, and no token", n, h, before)
    say(f"   it ends with {r}"[:300])
    entry = "Claude Code-credentials-" + hashlib.sha256(conf.encode()).hexdigest()[:8]
    say(f"in the keychain for this directory: {subprocess.run(['security', 'find-generic-password', '-s', entry], capture_output=True).returncode == 0}")
except Exception as e:
    say("failed:", repr(e))
finally:
    shutil.rmtree(root, ignore_errors=True)
