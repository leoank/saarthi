"""What hold.py is made of: places on this machine that note every byte and answer as the model that stands in, a hook port in place of
the node's, and one session of the installed Claude Code, which reaches nothing but this machine and has no login."""
import http.server, json, os, pathlib, re, shutil, socket, ssl, subprocess, sys, tempfile, threading, time, uuid

here = pathlib.Path(__file__).resolve().parent
CLAUDE = os.environ.get("CLAUDE") or re.search(r"exec (/nix/store/\S+/bin/claude) \"\$@\"", open(shutil.which("claude")).read())[1]
BOX = '(version 1)(allow default)(deny network-outbound (remote ip "*:*"))(allow network-outbound (remote ip "localhost:*"))' \
    '(deny process-exec (literal "/usr/bin/security"))(deny mach-lookup (global-name "com.apple.SecurityServer") (global-name "com.apple.securityd.xpc") (global-name "com.apple.secd"))'  # nor the keychain, where a login of this machine's would be
root = pathlib.Path(tempfile.mkdtemp(prefix="hold.")).resolve()
TOKEN, STORED = "a-token-that-is-none", "a-stored-token-that-is-none"
came = {}  # by the name of a place: all that was sent there
asked = []
answer = {"behavior": "allow"}  # the person's, or what makes it of what is asked


class Hooks(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        h = json.loads(self.rfile.read(int(self.headers["content-length"])))
        asked.append(h["hook_event_name"])
        out = {}
        if h["hook_event_name"] == "PermissionRequest":
            out = {"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": answer(h) if callable(answer) else answer}}
        data = json.dumps(out).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


hooks = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hooks)
threading.Thread(target=hooks.serve_forever, daemon=True).start()
ours = {"hooks": {e: [{"hooks": [{"type": "http", "url": f"http://127.0.0.1:{hooks.server_port}/hook", "timeout": 60}]}] for e in ["UserPromptSubmit", "PreToolUse", "PermissionRequest", "Stop"]}}
log = root / "model.jsonl"
model = subprocess.Popen([sys.executable, here.parent / "35-pi/model.py", "0", log])
while not (at := root / "model.jsonl.port").exists():
    time.sleep(0.05)
MODEL = int(at.read_text())


def carry(name, c):
    up = socket.create_connection(("127.0.0.1", MODEL))

    def back():
        try:
            while data := up.recv(65536):
                c.sendall(data)
            c.close()
        except OSError:
            pass

    threading.Thread(target=back, daemon=True).start()
    try:
        while data := c.recv(65536):
            came.setdefault(name, bytearray()).extend(data)
            up.sendall(data)
    except OSError:
        pass


def place(name, listener, before=lambda c: c):
    def one(c):
        try:
            c = before(c)
        except (OSError, ssl.SSLError) as e:
            came.setdefault(name, bytearray()).extend(f"[{e.__class__.__name__}]".encode())
            return
        if c:
            carry(name, c)

    def serve():
        while True:
            threading.Thread(target=one, args=(listener.accept()[0],), daemon=True).start()

    listener.listen()
    threading.Thread(target=serve, daemon=True).start()


def port(name, before=lambda c: c):
    s = socket.create_server(("127.0.0.1", 0))
    place(name, s, before)
    return f"http://127.0.0.1:{s.getsockname()[1]}"


def by_socket(name):
    path = f"/tmp/hold-{os.getpid()}-{name}.sock"
    s = socket.socket(socket.AF_UNIX)
    s.bind(path)
    place(name, s)
    return path


def certificate():
    def ssl_(*a):
        subprocess.run(["/usr/bin/openssl", *a], cwd=root, check=True, capture_output=True)
    (root / "san").write_text("subjectAltName=DNS:api.anthropic.com,DNS:*.anthropic.com,DNS:*.amazonaws.com,DNS:*.googleapis.com\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n")
    ssl_("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "ca.key", "-out", "ca.pem", "-subj", "/CN=nobody trusts this", "-days", "9")
    ssl_("req", "-newkey", "rsa:2048", "-nodes", "-keyout", "s.key", "-out", "s.csr", "-subj", "/CN=api.anthropic.com")
    ssl_("x509", "-req", "-in", "s.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial", "-out", "s.pem", "-days", "9", "-extfile", "san")
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    c.load_cert_chain(root / "s.pem", root / "s.key")
    c.set_alpn_protocols(["http/1.1"])
    return c


context = certificate()


def opens(name):
    """A proxy that opens what goes through it."""
    def before(c):
        head = b""
        while b"\r\n\r\n" not in head:
            if not (more := c.recv(4096)):
                return None
            head += more
        came.setdefault(name, bytearray()).extend(b"[proxied " + head.split(b"\r\n")[0] + b"]")
        c.sendall(b"HTTP/1.1 200 yes\r\n\r\n")
        return context.wrap_socket(c, server_side=True)
    return before


def session(name, files=lambda b: {}, env={}, settings={}, flags=(), own=None, stored=False, trust=lambda b: {}, prompts=("say hello",), mode="manual", cwd="up/work", prepare=None, by_file=False):
    """One session, and what became of it. `files` by their paths below its base, which it has to itself."""
    base = root / name
    for d in ("up/work", "cfg", "home"):
        (base / d).mkdir(parents=True)
    for path, text in files(base).items():
        (base / path).parent.mkdir(parents=True, exist_ok=True)
        (base / path).write_text(text if isinstance(text, str) else json.dumps(text))
    if prepare:
        prepare(base)
    cfg, work = base / "cfg", base / cwd
    (cfg / ".claude.json").write_text(json.dumps({"hasCompletedOnboarding": True, "projects": {str(p): {"hasTrustDialogAccepted": True} for p in trust(base)}}))
    if own:
        (cfg / "settings.json").write_text(json.dumps(own))
    if stored:
        login = {"accessToken": STORED, "refreshToken": "none", "expiresAt": int(time.time() * 1000) + 10**8, "scopes": ["user:inference", "user:profile"], "subscriptionType": "max"}
        (cfg / ".credentials.json").write_text(json.dumps({"claudeAiOauth": login}))
    came.clear()
    asked.clear()
    said = json.dumps({**ours, **settings})
    if by_file:
        (base / "given.json").write_text(said)
        said = str(base / "given.json")
    args = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--session-id", str(uuid.uuid4()), "--settings", said]
    args += [*(["--permission-mode", mode] if mode else []), *flags]
    its = {"HOME": str(base / "home"), "USER": "nobody", "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "SHELL": "/bin/sh", "TERM": "dumb", "LANG": "C.UTF-8", "CLAUDE_CONFIG_DIR": str(cfg), "DISABLE_AUTOUPDATER": "1"}
    its |= {} if stored else {"CLAUDE_CODE_OAUTH_TOKEN": TOKEN}
    its |= env
    p = subprocess.Popen(["/usr/bin/sandbox-exec", "-p", BOX, CLAUDE, *args], env=its, cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(base / "err", "w"), text=True, start_new_session=True)
    timer = threading.Timer(60, p.kill)
    timer.start()
    results, init = [], {}
    try:
        for prompt in prompts:
            p.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": f"do: {prompt}"}}) + "\n")
            p.stdin.flush()
            for line in p.stdout:
                m = json.loads(line)
                if m.get("subtype") == "init":
                    init = m
                if m.get("type") == "result":
                    results.append((m.get("result") or m.get("subtype") or "")[:160])
                    break
    except BrokenPipeError:
        pass
    timer.cancel()
    try:
        p.stdin.close()
        p.wait(10)
    except (subprocess.TimeoutExpired, BrokenPipeError):
        p.kill()
    where = {k: {"requests": len(re.findall(rb"(?:POST|GET) /", v)), "token": TOKEN.encode() in v or STORED.encode() in v, "prompt": b"do: " in v} for k, v in came.items()}
    left = sorted(f.name for f in base.glob("*-ran"))
    return {"case": name, "came to": where, "ran": left, "results": results, "asked": sorted(set(asked)), "init": init, "raw": b"".join(came.values()), "base": base}


def tell(r, **more):
    out = {k: r[k] for k in ("case", "came to", "ran", "results")} | more
    print(json.dumps(out), flush=True)


def over():
    model.terminate()
    model.wait()
    for f in pathlib.Path("/tmp").glob(f"hold-{os.getpid()}-*.sock"):
        f.unlink()
    print(root, file=sys.stderr)
