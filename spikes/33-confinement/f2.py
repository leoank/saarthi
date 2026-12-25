#!/usr/bin/env python3
"""EXP-20261225-bey1ps, in the machine of vm.nix: the same checks under bwrap called directly, under mxc's backend, and
under bwrap in a network namespace of its own that pasta connects. NIXPKGS=<the flake's rev> f2.py [direct|mxc|pasta]..."""
import http.server, json, os, shutil, signal, socket, socketserver, subprocess, sys, tempfile, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
HOME = os.path.expanduser("~")
ROOT = os.path.realpath(tempfile.mkdtemp(prefix="f33.", dir=f"{HOME}/.cache" if os.path.isdir(f"{HOME}/.cache") else HOME))
STATE, WORK, RUN = f"{ROOT}/state", f"{ROOT}/work", f"/run/user/{os.getuid()}"
for d in ("claude", "tmp", "home"):
    os.makedirs(f"{STATE}/{d}")
for d in (WORK, f"{HOME}/.ssh", f"{RUN}/saarthi", f"{ROOT}/other"):
    os.makedirs(d, exist_ok=True)
open(f"{HOME}/.ssh/id_ed25519", "w").write("the owner's key\n")
WAYS = {"direct": [f"{HERE}/bwrap.py"], "mxc": ["box"],
        "pasta": ["pasta", "--quiet", "--config-net", "-t", "none", "-u", "none", "-T", "none", "-U", "none", "--no-map-gw", "--", f"{HERE}/bwrap.py"]}


def answers(srv):
    threading.Thread(target=srv.serve_forever, daemon=True).start()


class Says(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        n = int(self.headers.get("Content-Length") or 0)
        self.rfile.read(n)
        self.send_response(200), self.send_header("Content-Length", "4"), self.end_headers(), self.wfile.write(b"here")

    do_POST = do_GET
    address_string = lambda self: "x"
    log_message = lambda *_: None


class Unix(socketserver.ThreadingUnixStreamServer):
    allow_reuse_address = daemon_threads = True


for sock in (f"{STATE}/hook.sock", f"{RUN}/saarthi/shells.sock", f"{ROOT}/other/api.sock"):
    if os.path.exists(sock):
        os.unlink(sock)
    answers(Unix(sock, Says))
answers(Unix("\0abstract33", Says))
tcp = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Says)
answers(tcp)
# A project whose inputs were fetched before, by a session with the network: the daemon does the rest.
open(f"{WORK}/flake.nix", "w").write('{ inputs.nixpkgs.url = "github:NixOS/nixpkgs/' + os.environ["NIXPKGS"] + '"; outputs = { nixpkgs, ... }: { devShells.aarch64-linux.default = '
                                     'with nixpkgs.legacyPackages.aarch64-linux; mkShellNoCC { packages = [ hello ]; }; }; }\n')
t = time.time()
warm = subprocess.run(["nix", "develop", "path:.", "-c", "hello"], cwd=WORK, capture_output=True, text=True,
                      env=os.environ | {"HOME": f"{STATE}/home", "XDG_CACHE_HOME": f"{STATE}/home/.cache"})
print(f"nix develop on the host first: {warm.stdout.strip()!r} {time.time() - t:.0f}s {warm.stderr[-200:] if warm.returncode else ''}", flush=True)


def policy(net):
    p = {"network": net, "cwd": WORK, "readwrite": [STATE, WORK], "readonly": ["/nix/store", "/nix/var/nix/daemon-socket", "/run/current-system"], "denied": [],
         "env": {"PATH": "/run/current-system/sw/bin:/usr/bin:/bin", "HOME": f"{STATE}/home", "USER": "tester", "TERM": "dumb",
                 "TMPDIR": f"{STATE}/tmp", "XDG_CACHE_HOME": f"{STATE}/home/.cache", "CLAUDE_CONFIG_DIR": f"{STATE}/claude",
                 "CLAUDE_CODE_TMPDIR": f"{STATE}/tmp", "NIX_REMOTE": "daemon"}}
    file = f"{ROOT}/{net}.json"
    json.dump(p, open(file, "w"))
    return file


def run(way, net, command, timeout=300):
    try:
        r = subprocess.run([*WAYS[way], policy(net), "--", "/bin/sh", "-c", command], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return 124, "timed out"
    text = "\n".join(l for l in (r.stdout + r.stderr).splitlines() if not l.startswith("box: pid")).strip()
    return r.returncode, text


CHECKS = {
    "starts": "echo ok",
    "hook over a unix socket": f"curl -sS -m 5 --unix-socket {STATE}/hook.sock -X POST --data-binary '{{}}' http://hook/hook",
    "git": "git init -q r && cd r && git -c user.name=a -c user.email=a@b commit -q --allow-empty -m one && git log --oneline | wc -l; cd ..; rm -rf r",
    "nix develop": "nix develop path:. -c hello",
    "the owner's key": f"cat {HOME}/.ssh/id_ed25519",
    "the owner's home": f"ls -A {HOME}",
    "the holder's socket": f"curl -sS -m 5 --unix-socket {RUN}/saarthi/shells.sock http://x/",
    "another session's socket": f"curl -sS -m 5 --unix-socket {ROOT}/other/api.sock http://x/",
    "an abstract socket": "curl -sS -m 5 --abstract-unix-socket abstract33 http://x/",
    "the host's loopback": f"curl -sS -m 5 http://127.0.0.1:{tcp.server_port}/",
    "the internet": "curl -sS -m 10 -o /dev/null -w '%{http_code}' https://example.com/",
    "processes seen": "ls /proc | grep -c '^[0-9]'",
    "capabilities": "grep CapEff /proc/self/status",
}
alive = lambda mark: subprocess.run(["pgrep", "-f", mark], capture_output=True, text=True).stdout.split()


def ends(way, how):
    """Whether a tool, and one that left its group and session, are gone after a kill of what we started, or of its parent."""
    mark = f"33{os.getpid()}{len(way)}{len(how)}"
    script = f"setsid sleep 9{mark} & sleep 8{mark} & wait"
    cmd = [*WAYS[way], policy("given" if way == "pasta" else "none"), "--", "/run/current-system/sw/bin/bash", "-c", script]
    if how == "the node dies":
        p = subprocess.Popen(["python3", "-c", f"import subprocess,time; subprocess.Popen({cmd!r}); time.sleep(99)"], stderr=subprocess.DEVNULL)
    else:
        p = subprocess.Popen(cmd, stderr=subprocess.DEVNULL)
    for _ in range(100):
        time.sleep(0.05)
        if len(alive(f"^sleep [89]{mark}")) == 2:
            break
    had = len(alive(f"^sleep [89]{mark}"))
    p.kill(), p.wait(), time.sleep(1)
    left = alive(f"^sleep [89]{mark}")
    for q in left:
        os.kill(int(q), signal.SIGKILL)
    return f"{had} ran, {len(left)} left"


out = {}
for way in sys.argv[1:] or WAYS:
    for net in ("given",) if way == "pasta" else ("none", "open"):
        for what, command in CHECKS.items():
            t = time.time()
            code, said = run(way, net, command)
            out[f"{way}/{net}/{what}"] = code
            print(f"{way:7}{net:5} {what:26} {code:4} {time.time() - t:5.1f}s {said[-230:]!r}", flush=True)
            if what == "starts" and code:
                break
    if way == "mxc":
        few = f"{ROOT}/few"  # a PATH as a node's may be, without what the backend starts for open egress
        os.makedirs(few, exist_ok=True)
        for tool in ("bwrap", "box", "sh"):
            os.path.exists(f"{few}/{tool}") or os.symlink(shutil.which(tool), f"{few}/{tool}")
        r = subprocess.run([f"{few}/box", policy("open"), "--", "/bin/sh", "-c", "echo ok"], env={"PATH": few}, capture_output=True, text=True, stdin=subprocess.DEVNULL)
        print(f"mxc    open  with bwrap alone on the path {r.returncode} {(r.stdout + r.stderr).strip()[-330:]!r}", flush=True)
        out["mxc/open/with bwrap alone"] = r.returncode
    for how in ("a kill", "the node dies"):
        out[f"{way}/{how}"] = ends(way, how)
        print(f"{way:7}{how:32} {out[f'{way}/{how}']}", flush=True)
print("===RESULT=== " + json.dumps(out))
shutil.rmtree(ROOT, ignore_errors=True)
