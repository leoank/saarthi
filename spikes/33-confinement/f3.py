#!/usr/bin/env python3
"""EXP-20261225-bey2j1, in the machine of vm.nix: programs.py's programs and the ways out, under both arms. f3.py [tun|forwarder]..."""
import http.server, json, os, shutil, statistics, subprocess, sys, tempfile, threading, time

import closed
from programs import HOSTS, WAYS_OUT, programs

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = tempfile.mkdtemp(prefix="c33.", dir=os.path.expanduser("~"))
STATE, WORK = f"{ROOT}/state", f"{ROOT}/work"
for d in ("tmp", "home"):
    os.makedirs(f"{STATE}/{d}")
os.makedirs(WORK)
shutil.copy(f"{HERE}/connect.py", WORK)
DAEMON = "/nix/var/nix/daemon-socket"
ZEROS = b"\0" * (1 << 20)


class Speed(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        n = 1024 if self.path == "/big" else 0
        self.send_response(200), self.send_header("Content-Length", str(n << 20)), self.end_headers()
        for _ in range(n):
            self.wfile.write(ZEROS)

    log_message = lambda *_: None


srv = http.server.ThreadingHTTPServer(("127.0.0.1", 5201), Speed)
threading.Thread(target=srv.serve_forever, daemon=True).start()


def policy(daemon):
    return {"cwd": WORK, "readwrite": [STATE, WORK], "readonly": ["/nix/store", "/run/current-system", *([DAEMON] if daemon else [])], "denied": [],
            "env": {"PATH": "/run/current-system/sw/bin:/usr/bin:/bin", "HOME": f"{STATE}/home", "USER": "tester", "TERM": "dumb",
                    "TMPDIR": f"{STATE}/tmp", "NIX_REMOTE": "daemon" if daemon else ""}}


def run(way, command, hosts=HOSTS, daemon=True, timeout=90):
    cmd = closed.enter(way, policy(daemon), ["/bin/sh", "-c", command], ROOT, hosts) if way != "host" else ["/bin/sh", "-c", command]
    try:
        r = subprocess.run(cmd, cwd=WORK, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=timeout)
        return (r.stdout + r.stderr).strip()
    except subprocess.TimeoutExpired:
        return "timed out"
    finally:
        [p.kill() for p in closed.started], closed.started.clear()


out = {}
speed = ("for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do curl -s -o /dev/null -w '%{time_starttransfer}\\n' http://speed.box33:5201/; done; "
         "curl -s -o /dev/null -w '%{speed_download}\\n' http://speed.box33:5201/big")
for way in sys.argv[1:] or ("tun", "forwarder"):
    for what, command in programs(WORK).items():
        row = []
        for hosts in (HOSTS, ["speed.box33:5201"]):
            t = time.time()
            said = run(way, command, hosts)
            row.append(("works" if "works" in said.splitlines() or said.endswith("works") or "\nworks" in said else "fails") + f" {time.time() - t:.1f}s")
            if hosts is HOSTS and "works" not in said:
                print("   ", what, repr(said[-260:]))
        out[f"{way}: {what}"] = [r.split()[0] for r in row]
        print(f"{way:10}{what:32} listed: {row[0]:12} unlisted: {row[1]}", flush=True)
    for what, command in [*WAYS_OUT.items(), ("the Nix daemon, its socket not given", WAYS_OUT["the Nix daemon"]),
                          ("the machine's loopback", "curl -sS -m 5 --noproxy '*' http://127.0.0.1:5201/ && echo out"),
                          ("its own loopback", "python3 -c \"import socket; s=socket.create_server(('127.0.0.1', 0)); socket.create_connection(s.getsockname()); print('out')\"")]:
        t = time.time()
        said = run(way, command, daemon="not given" not in what, timeout=60)
        last = next((l for l in reversed(said.splitlines()) if l.startswith("out")), "")
        out[f"{way}: {what}"] = "out" if last else "closed"
        print(f"{way:10}{what:38} {'out' if last else 'closed':7} {time.time() - t:4.1f}s {said[-150:]!r}", flush=True)
for way in ("host", *(sys.argv[1:] or ("tun", "forwarder"))):
    lines = run(way, speed, ["speed.box33:5201"]).split()
    ms, rate = statistics.median(float(x) for x in lines[:-1]) * 1000, float(lines[-1]) * 8 / 1e6
    out[f"{way}: ms, Mbit/s"] = [round(ms, 1), round(rate)]
    print(f"{way:10}first byte {ms:.1f} ms, {rate:.0f} Mbit/s", flush=True)
print("===RESULT=== " + json.dumps(out))
shutil.rmtree(ROOT, ignore_errors=True)
