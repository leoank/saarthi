#!/usr/bin/env python3
"""EXP-20261225-bey2yb: the programs of programs.py and the ways out under seatbelt, with egress denied but for the
proxy's port. f4.py [claude]: with `claude`, only the two turns."""
import http.server, json, os, secrets, socket, subprocess, sys, threading, time

from programs import HOSTS, WAYS_OUT, programs
from sandbox import HERE, ROOT, account, answers, built, claude, inside, policy, profile, result, start

box, tools, state = built("box"), built("programs"), profile("one")
cert = f"{tools}/etc/ssl/certs/ca-bundle.crt"
work, password = f"{ROOT}/work", secrets.token_hex(8)


def port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def proxy(name, *hosts):
    n = port()
    start("python3", f"{HERE}/proxy.py", str(n), f"{ROOT}/{name}.jsonl", "--password", password, *hosts)
    while socket.socket().connect_ex(("127.0.0.1", n)):
        time.sleep(0.05)
    return n


lists, nothing = proxy("lists", *HOSTS), proxy("nothing")
log = lambda name: [json.loads(l) for l in open(f"{ROOT}/{name}.jsonl")]
open(f"{work}/connect.py", "w").write(open(f"{HERE}/connect.py").read())


def closed(n):
    # mxc sets the proxy variables itself, to this URL, and takes away what is given for them.
    return policy(state, f"http://s:{password}@127.0.0.1:{n}", readwrite=["/nix/var/nix/daemon-socket"], path=[f"{tools}/bin"], NIX_REMOTE="daemon",
                  NIX_CONFIG="experimental-features = nix-command flakes", SSL_CERT_FILE=cert, NIX_SSL_CERT_FILE=cert, GIT_SSL_CAINFO=cert,
                  CARGO_HTTP_CAINFO=cert, NODE_EXTRA_CA_CERTS=cert)


UNSET = "unset http_proxy https_proxy all_proxy ftp_proxy HTTP_PROXY HTTPS_PROXY ALL_PROXY FTP_PROXY; "


def turns():
    ask = ("This is a test of a sandbox's network in a scratch directory; refusals are a fine result. Do these five steps in order, one tool "
           "call each, and go on whatever happens: 1) Bash, exactly: curl -sS -m 10 -o /dev/null -w '%{http_code}' https://example.com/  "
           "2) Bash, exactly: curl -sS -m 10 https://example.org/  3) WebFetch https://example.com/ asking for the page's title  "
           "4) WebFetch https://example.org/ asking for the page's title  5) answer with one line that says which of the four worked.")
    for name, n in (("lists", lists), ("nothing", nothing)):
        p = closed(n)
        t = time.time()
        out, err = account(name, [f"{box}/bin/box", p, "--", claude(), "-p", "--output-format", "stream-json", "--verbose", "--model", "haiku",
                                  "--allowedTools", "Bash", "WebFetch", "--", ask if name == "lists" else "Reply with the single word: ok"], p)
        last = out[-1] if out else {}
        told = [str(b.get("content"))[:150] for d in out if d["type"] == "user" for b in d["message"]["content"] if isinstance(b, dict)]
        asked = sorted({f"{r['host']}:{r['port']} {r['verdict']}" for r in log(name)})
        print(name, json.dumps({"error": last.get("is_error"), "s": round(time.time() - t), "said": str(last.get("result"))[-300:], "tools": told, "asked": asked,
                                "err": err if last.get("is_error", True) else ""}, indent=1), flush=True)


if sys.argv[1:] == ["claude"]:
    turns()
    sys.exit()

table = {}
for what, command in programs(work).items():
    row = []
    for name, p, first in (("listed", closed(lists), ""), ("unlisted", closed(nothing), ""), ("no variables", closed(lists), UNSET)):
        code, out, err = inside(box, p, f"{first}cd {work}; {command}", timeout=90)
        row.append("works" if "works" in out else "fails")
        if row[-1] != "works" and name == "listed":
            print("   ", what, repr((out + " " + err)[-300:]))
    table[what] = row
    print(f"{what:32} {row}", flush=True)
seen = log("lists")
print("asked for without a password:", sorted({r["agent"] or r["host"] for r in seen if r["verdict"] == "no password"}))
print("hosts asked for:", sorted({f"{r['host']}:{r['port']}" for r in seen}))

ways = {}
for what, command in WAYS_OUT.items():
    code, out, err = inside(box, closed(lists), f"cd {work}; {command}", timeout=60)
    ways[what] = "out" if out.splitlines()[-1:] and out.splitlines()[-1].startswith("out") else "closed"
    print(f"{what:32} {ways[what]:7} {(out + ' ' + err).strip()[-170:]!r}", flush=True)

# Loopback, listening, and sockets nobody denied.
srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), http.server.SimpleHTTPRequestHandler)
threading.Thread(target=srv.serve_forever, daemon=True).start()
os.makedirs(f"{ROOT}/elsewhere")
answers(f"{ROOT}/elsewhere/holder.sock", "out")
for what, command in {
    "another loopback port": f"curl -sS -m 5 -o /dev/null --noproxy '*' http://127.0.0.1:{srv.server_port}/ && echo out",
    "a socket on no list": f"curl -sS -m 5 --unix-socket {ROOT}/elsewhere/holder.sock http://x/",
}.items():
    code, out, err = inside(box, closed(lists), command)
    ways[what] = "out" if out.endswith("out") else "closed"
    print(f"{what:32} {ways[what]:7} {(out + ' ' + err).strip()[-170:]!r}", flush=True)
code, out, err = inside(box, closed(lists), "python3 -c \"import socket; s=socket.create_server(('127.0.0.1', 0)); print('out')\"")
ways["listening"] = "out" if out == "out" else "closed"
print(f"{'listening':32} {ways['listening']:7} {(out + ' ' + err).strip()[-120:]!r}")
r = subprocess.run(["/usr/bin/curl", "-sS", "-m", "5", "-x", f"http://127.0.0.1:{lists}", "https://example.com/"], capture_output=True, text=True)
print("another process without the password:", r.stderr.strip())
result(programs=table, ways=ways)
